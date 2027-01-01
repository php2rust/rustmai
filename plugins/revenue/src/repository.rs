//! `Repository/RevenueRepository.php`: each payment counts on its day.
//!
//! An invoice that is paid at once is "paid". More payments are "partial",
//! unless they alone settle the invoice in the selected period.

use std::collections::{BTreeMap, BTreeSet};

use kimai_rs::doctrine::entity::{id_of, read_text, text};
use kimai_rs::doctrine::mapping::{INVOICE, INVOICE_META, USER};
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING};
use kimai_rs::repository::choices::add_permissions;
use kimai_rs::repository::query::Viewer;
use kimai_rs::repository::{find_by_ids, list, objects};
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::value::string::strnatcasecmp;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query::expr::Andx;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::account::{Account, Payment, sum};
use crate::correction::{Links, is_correction, is_credit, rest};
use crate::field::{self, HISTORY, WRITE_OFF_DATE};
use crate::filter::{EXCLUDE, Filter, Query, is_match};
use crate::invoice::{Cents, Invoice};
use crate::ledger::{Ledger, PARTIAL, UNPAID, is_written_off};
use crate::sums::{
    Cancellations, Invoices, Line, Lines, Part, When, WriteOff, created, write_offs, year,
};

/// The text for the search in an invoice: its id, the description and the
/// name of the customer.
struct Description {
    id: i64,
    texts: [String; 2],
}

/// `RevenueRepository` for a request of a user.
pub(crate) struct Revenues<'a> {
    pub(crate) ledger: &'a Ledger<'a>,
    pub(crate) viewer: &'a Viewer,
    pub(crate) default_currency: &'a str,
    links: Links,
    descriptions: Vec<Description>,
}

/// The ids of the results of a query.
fn ids(builder: &QueryBuilder) -> Result<Vec<i64>, Thrown> {
    let values = run_now(builder.get_query()?.get_single_column_result())?;
    let ids = values.as_array().into_iter().flat_map(PhpArray::values);
    let ids = ids.filter_map(text);
    Ok(ids.filter_map(|id| id.parse().ok()).collect())
}

fn invoices(builder: &QueryBuilder) -> Result<Vec<Invoice>, Thrown> {
    Ok(objects(builder)?.into_iter().map(Invoice).collect())
}

/// An own field with the name in a parameter that has a value.
fn has_field(ledger: &Ledger<'_>, alias: &str, parameter: &str) -> Result<QueryBuilder, Thrown> {
    let mut field = ledger.database.manager()?.create_query_builder();
    field
        .select(vec![format!("{alias}.id").into()])?
        .from(INVOICE_META, alias, None)?
        .and_where(vec![format!("{alias}.invoice = i").into()])?
        .and_where(vec![format!("{alias}.name = :{parameter}").into()])?
        .and_where(vec![format!("{alias}.value IS NOT NULL").into()])?;
    Ok(field)
}

/// The tax in the open rest of an invoice.
fn rest_tax(invoice: &Invoice, rest: Cents) -> Result<Cents, Thrown> {
    let total = invoice.total()?;
    Ok(invoice.tax_for(total)? - invoice.tax_for(total - rest)?)
}

impl<'a> Revenues<'a> {
    pub(crate) fn new(
        ledger: &'a Ledger<'a>,
        viewer: &'a Viewer,
        default_currency: &'a str,
        query: &Query,
    ) -> Result<Self, Thrown> {
        let has_term = query.filters.iter().any(|(_, row)| !row.term.is_empty());
        let descriptions = if has_term {
            descriptions(ledger)?
        } else {
            Vec::new()
        };
        Ok(Self {
            links: ledger.links(None)?,
            ledger,
            viewer,
            default_currency,
            descriptions,
        })
    }

    /// `evaluate($query, $user)`.
    pub(crate) fn lines(&self, query: &Query) -> Result<Lines, Thrown> {
        let mut lines = Lines::default();
        if query.has(&[PAID, PARTIAL]) {
            for invoice in self.payment_candidates(query)? {
                self.add_payments(&mut lines, query, &invoice)?;
            }
        }
        if query.has(&[UNPAID, NEW, PENDING]) {
            self.add_open(&mut lines, query)?;
            self.add_open_corrections(&mut lines, query)?;
        }
        Ok(lines)
    }

    /// `evaluateYear(…)`: the months of a year.
    pub(crate) fn year(&self, query: &Query) -> Result<Value, Thrown> {
        year(&self.lines(query)?, self.default_currency)
    }

    fn corrections(&self, invoice: &Invoice) -> Result<&[Invoice], Thrown> {
        Ok(self.links.get(&invoice.id()?).map_or(&[], Vec::as_slice))
    }

    fn account(&self, invoice: &Invoice) -> Result<Account, Thrown> {
        let payments = self.ledger.payments(invoice)?;
        Account::new(invoice, payments, self.corrections(invoice)?)
    }

    fn add_payments(
        &self,
        lines: &mut Lines,
        query: &Query,
        invoice: &Invoice,
    ) -> Result<(), Thrown> {
        let account = self.account(invoice)?;
        // Without a correction, it is not known if the money went back.
        let is_excluded = invoice.is(&[CANCELED])?
            && self.corrections(invoice)?.is_empty()
            && !is_written_off(invoice)?;
        let (total, required) = (invoice.total()?, account.required()?);
        let has_more = account.is_complete && account.payments.len() > 1;
        let mut paid = 0;
        for payment in &account.payments {
            let before = paid;
            paid += payment.amount;
            // All parts together have exactly the tax of the invoice.
            let tax = invoice.tax_for(paid)? - invoice.tax_for(before)?;
            // More than the total, such as interest, has no tax.
            let over = if total > 0 {
                payment.amount.min((paid - total).max(0))
            } else {
                0
            };
            let is_settled =
                account.is_complete && is_settled(&account, payment, before, required, query);
            let status = if is_settled { PAID } else { PARTIAL };
            let Some(day) = &payment.day else {
                if !is_excluded && (query.has(&[status]) || account.is_complete) {
                    lines.undated.add(invoice)?;
                }
                continue;
            };
            if is_excluded {
                if query.has_day(day) {
                    let number = invoice.number()?;
                    let key = Key::from(number.as_str());
                    lines.canceled.insert(key, number.into());
                }
                continue;
            }
            if !query.has(&[status]) || !query.has_day(day) {
                continue;
            }
            let part = if has_more && before > 0 && before < required && paid >= required {
                Part::Rest
            } else if has_more && paid < required {
                Part::Installment
            } else {
                Part::Full
            };
            let line = Line {
                invoice: invoice.clone(),
                status: status.to_owned(),
                when: Some(When::Payment(day.clone())),
                gross: payment.amount - over,
                tax,
                part,
                original: None,
            };
            if over > 0 {
                let overpayment = Line {
                    gross: over,
                    tax: 0,
                    part: Part::Overpayment,
                    ..line.clone()
                };
                if line.gross != 0 {
                    lines.all.push(line);
                }
                lines.all.push(overpayment);
            } else {
                lines.all.push(line);
            }
        }
        if query.has(&[PAID]) {
            add_refunds(lines, query, invoice, &account)?;
        }
        Ok(())
    }

    /// `addOpen(…)`: only the open rest counts.
    fn add_open(&self, lines: &mut Lines, query: &Query) -> Result<(), Thrown> {
        let mut builder = self.filtered(query)?;
        builder
            .and_where(vec!["i.status IN (:status)".into()])?
            .set_parameter(
                "status",
                PhpArray::list([NEW, PENDING].map(Value::from)),
                None,
            );
        self.exclude_corrections(&mut builder)?;
        for (name, operator, date) in [
            ("begin", ">=", &query.range.begin),
            ("end", "<=", &query.range.end),
        ] {
            if let Some(date) = date {
                let date = php2rs_compatibility_tools::date::object::DateTime::object(date.clone());
                builder
                    .and_where(vec![format!("i.createdAt {operator} :{name}").into()])?
                    .set_parameter(name, date, None);
            }
        }
        for invoice in invoices(&builder)? {
            let Some(status) = open_status(&invoice, query)? else {
                continue;
            };
            let open = self.account(&invoice)?.open();
            if open == 0 && invoice.exact_total()? > 0.0 {
                continue;
            }
            let part = if open == invoice.total()? {
                Part::Full
            } else {
                Part::Rest
            };
            lines.all.push(Line {
                when: created(&invoice)?.map(When::Invoice),
                tax: rest_tax(&invoice, open)?,
                invoice,
                status,
                gross: open,
                part,
                original: None,
            });
        }
        Ok(())
    }

    /// The corrections have the filters of their originals.
    fn add_open_corrections(&self, lines: &mut Lines, query: &Query) -> Result<(), Thrown> {
        for original in self.originals(query)? {
            // The correction lowers the amount that is written off.
            if is_written_off(&original)? {
                continue;
            }
            let corrections = self.corrections(&original)?;
            let open = self.account(&original)?.open_corrections(corrections)?;
            for correction in corrections {
                let amount = open.get(&correction.id()?);
                let status = open_status(correction, query)?;
                let (Some(&amount), Some(status)) = (amount, status) else {
                    continue;
                };
                let created = created(correction)?;
                if !created.as_ref().is_some_and(|date| query.has_instant(date)) {
                    continue;
                }
                lines.all.push(Line {
                    invoice: correction.clone(),
                    status,
                    when: created.map(When::Invoice),
                    gross: amount,
                    tax: correction.tax_for(amount)?,
                    part: Part::Full,
                    original: Some(original.clone()),
                });
            }
        }
        Ok(())
    }

    /// `findFaulty(…)`: the invoices with a day of payment but no amount, in
    /// all periods.
    pub(crate) fn faulty(&self, query: &Query) -> Result<Invoices, Thrown> {
        let mut builder = self.filtered(query)?;
        let mut amount = has_field(self.ledger, "p", "paidField")?;
        amount.and_where(vec!["p.value NOT IN (:noAmount)".into()])?;
        let expr = builder.expr();
        let has_none = expr.not(expr.exists(amount.get_dql()?));
        let nothing = PhpArray::list(["", "0", "0.00"].map(Value::from));
        builder
            .and_where(vec!["i.paymentDate IS NOT NULL".into()])?
            .and_where(vec![has_none.into()])?
            .set_parameter("paidField", field::PAID, None)
            .set_parameter("noAmount", nothing, None);
        let mut faulty = Invoices::default();
        for invoice in invoices(&builder)? {
            // The open amount of the original can contain all of a correction.
            if !is_correction(&invoice)? || self.ledger.original(&invoice)?.is_none() {
                faulty.add(&invoice)?;
            }
        }
        Ok(faulty)
    }

    /// `findCancellations(…)`: the canceled invoices with their corrections,
    /// if one of them is from the period.
    pub(crate) fn cancellations(&self, query: &Query) -> Result<Cancellations, Thrown> {
        let mut cancellations = Cancellations::default();
        let mut builder = self.filtered(query)?;
        builder
            .and_where(vec!["i.status = :status".into()])?
            .set_parameter("status", CANCELED, None);
        self.exclude_corrections(&mut builder)?;
        for invoice in invoices(&builder)? {
            if is_written_off(&invoice)? {
                continue;
            }
            let corrections = self.corrections(&invoice)?;
            let mut is_inside = false;
            for member in std::iter::once(&invoice).chain(corrections) {
                let created = created(member)?;
                is_inside |= created.is_some_and(|date| query.has_instant(&date));
            }
            if is_inside {
                let payments = self.ledger.payments(&invoice)?;
                let mut days = payments.iter().rev();
                let last = days.find_map(|payment| payment.day.as_deref());
                cancellations.add(&invoice, corrections, !payments.is_empty(), last)?;
            }
        }
        let mut builder = self.filtered(query)?;
        builder.and_where(vec!["i.total < 0".into()])?;
        self.exclude_corrections(&mut builder)?;
        for invoice in invoices(&builder)? {
            if !is_credit(&invoice)? {
                cancellations.unlinked.add(&invoice)?;
            }
        }
        Ok(cancellations)
    }

    /// `findWriteOffs(…)`: the invoices that were written off in the period.
    pub(crate) fn write_offs(&self, query: &Query) -> Result<Value, Thrown> {
        let mut builder = self.filtered(query)?;
        let write_off = has_field(self.ledger, "w", "writeOff")?.get_dql()?;
        let exists = builder.expr().exists(write_off);
        builder
            .and_where(vec![exists.into()])?
            .set_parameter("writeOff", WRITE_OFF_DATE, None);
        let mut rows = Vec::new();
        for invoice in invoices(&builder)? {
            if !is_written_off(&invoice)? {
                continue;
            }
            let day = invoice.field(WRITE_OFF_DATE)?;
            let Some(day) = day.filter(|day| query.has_day(day)) else {
                continue;
            };
            let claim = rest(&invoice, self.corrections(&invoice)?)?;
            let paid = sum(&self.ledger.payments(&invoice)?);
            let gross = (claim - paid).max(0);
            rows.push(WriteOff {
                tax: rest_tax(&invoice, gross)?,
                invoice,
                day,
                paid,
                gross,
            });
        }
        rows.sort_by(|one, other| other.day.cmp(&one.day));
        write_offs(&rows)
    }

    /// `findOriginals(…)`.
    fn originals(&self, query: &Query) -> Result<Vec<Invoice>, Thrown> {
        if self.links.is_empty() {
            return Ok(Vec::new());
        }
        let mut builder = self.filtered(query)?;
        builder
            .and_where(vec!["i.id IN (:originals)".into()])?
            .set_parameter("originals", self.original_ids(), None);
        invoices(&builder)
    }

    fn original_ids(&self) -> Value {
        list(&self.links.keys().copied().collect::<Vec<_>>())
    }

    /// `excludeCorrections($qb, $links)`: they belong to their originals.
    fn exclude_corrections(&self, builder: &mut QueryBuilder) -> Result<(), Thrown> {
        let corrections = self.links.values().flatten().map(Invoice::id);
        let corrections = corrections.collect::<Result<Vec<_>, _>>()?;
        if !corrections.is_empty() {
            builder
                .and_where(vec!["i.id NOT IN (:corrections)".into()])?
                .set_parameter("corrections", list(&corrections), None);
        }
        Ok(())
    }

    /// `findPaymentCandidates(…)`: [`Self::add_payments`] examines the exact
    /// days.
    fn payment_candidates(&self, query: &Query) -> Result<Vec<Invoice>, Thrown> {
        let mut builder = self.filtered(query)?;
        let expr = builder.expr();
        let is_inside = expr.and_x(vec!["i.paymentDate IS NOT NULL".into()])?;
        let has_no_day = expr.and_x(vec!["i.paymentDate IS NULL".into()])?;
        if let Some(begin) = &query.range.begin {
            is_inside.add("i.paymentDate >= :beginDay")?;
            builder.set_parameter("beginDay", begin.format(crate::invoice::DAY), None);
        }
        if let Some(end) = &query.range.end {
            is_inside.add("i.paymentDate <= :endDay")?;
            builder.set_parameter("endDay", end.format(crate::invoice::DAY), None);
            // No one paid an invoice before it was there.
            has_no_day.add("i.createdAt <= :end")?;
            let end = php2rs_compatibility_tools::date::object::DateTime::object(end.clone());
            builder.set_parameter("end", end, None);
        }
        let history = expr.exists(has_field(self.ledger, "h", "history")?.get_dql()?);
        let candidates = expr.or_x(vec![is_inside.into(), has_no_day.into(), history.into()])?;
        if !self.links.is_empty() {
            // The money can go back in another period.
            candidates.add("i.id IN (:originals)")?;
            builder.set_parameter("originals", self.original_ids(), None);
        }
        self.exclude_corrections(&mut builder)?;
        let statuses = PhpArray::list([PAID, PENDING, CANCELED].map(Value::from));
        builder
            .and_where(vec!["i.status IN (:status)".into()])?
            .and_where(vec![candidates.into()])?
            .set_parameter("status", statuses, None)
            .set_parameter("history", HISTORY, None);
        invoices(&builder)
    }

    /// `createFilteredQueryBuilder($query, $user)`.
    fn filtered(&self, query: &Query) -> Result<QueryBuilder, Thrown> {
        let mut builder = visible(self.ledger, self.viewer)?;
        let selected = builder.expr().or_x(Vec::new())?;
        for (index, (_, filter)) in query.filters.iter().enumerate() {
            if filter.has_condition() {
                selected.add(self.condition(&mut builder, filter, &format!("f{index}"))?)?;
            }
        }
        if selected.count() > 0 {
            builder.and_where(vec![selected.into()])?;
        }
        Ok(builder)
    }

    /// `createCondition($qb, $filter, $prefix)`: all values of a row apply.
    fn condition(
        &self,
        builder: &mut QueryBuilder,
        filter: &Filter,
        prefix: &str,
    ) -> Result<Andx, Thrown> {
        let condition = builder.expr().and_x(Vec::new())?;
        if !filter.term.is_empty() {
            let mut ids = self.ids_by_text(filter)?;
            // An empty list would exclude all invoices.
            if ids.is_empty() {
                ids.push(0);
            }
            let operator = if filter.term_mode == EXCLUDE {
                "NOT IN"
            } else {
                "IN"
            };
            condition.add(format!("i.id {operator} (:{prefix}_text)"))?;
            builder.set_parameter(format!("{prefix}_text"), list(&ids), None);
        }
        if let Some(user) = filter.user {
            let operator = if filter.user_mode == EXCLUDE {
                "!="
            } else {
                "="
            };
            condition.add(format!("i.user {operator} :{prefix}_user"))?;
            builder.set_parameter(format!("{prefix}_user"), user, None);
        }
        Ok(condition)
    }

    /// `findIdsByText($filter)`.
    fn ids_by_text(&self, filter: &Filter) -> Result<Vec<i64>, Thrown> {
        let pattern = filter.pattern()?;
        let mut ids = Vec::new();
        for Description {
            id,
            texts: [comment, customer],
        } in &self.descriptions
        {
            if is_match(&pattern, comment)? || is_match(&pattern, customer)? {
                ids.push(*id);
            }
        }
        Ok(ids)
    }

    /// `assignFilters($query, $positions)`: the first row of the filters for
    /// each invoice.
    pub(crate) fn assigned(
        &self,
        query: &Query,
        lines: &[Line],
    ) -> Result<BTreeMap<i64, Key>, Thrown> {
        let mut assigned = BTreeMap::new();
        let found = lines.iter().map(|line| line.filter_invoice().id());
        let found = found.collect::<Result<BTreeSet<_>, _>>()?;
        if found.is_empty() {
            return Ok(assigned);
        }
        let found: Vec<_> = found.into_iter().collect();
        for (key, filter) in &query.filters {
            if !filter.has_condition() {
                continue;
            }
            let mut builder = self.ledger.database.manager()?.create_query_builder();
            let condition = self.condition(&mut builder, filter, "f")?;
            builder
                .select(vec!["i.id".into()])?
                .from(INVOICE, "i", None)?
                .and_where(vec!["i.id IN (:ids)".into()])?
                .and_where(vec![condition.into()])?
                .set_parameter("ids", list(&found), None);
            for id in ids(&builder)? {
                assigned.entry(id).or_insert_with(|| key.clone());
            }
        }
        Ok(assigned)
    }
}

/// `createQueryBuilder($user)`: the invoices that the user can see, as in the
/// list of the invoices.
fn visible(ledger: &Ledger<'_>, viewer: &Viewer) -> Result<QueryBuilder, Thrown> {
    let mut builder = ledger.database.manager()?.create_query_builder();
    builder
        .select(["i", "c", "m", "u"].map(Into::into).into())?
        .from(INVOICE, "i", None)?
        .left_join("i.customer", "c", None, None, None)?
        .left_join("i.meta", "m", None, None, None)?
        .left_join("i.user", "u", None, None, None)?
        .order_by("i.id", None)?;
    add_permissions(&mut builder, viewer, &["c"])?;
    Ok(builder)
}

/// `findCreators($user)`: the names and the ids of the users who made the
/// visible invoices.
pub(crate) fn creators(ledger: &Ledger<'_>, viewer: &Viewer) -> Result<Vec<(String, i64)>, Thrown> {
    let mut builder = visible(ledger, viewer)?;
    builder
        .select(vec!["DISTINCT IDENTITY(i.user)".into()])?
        .reset_dql_part("orderBy");
    let mut creators = Vec::<(String, i64)>::new();
    for user in find_by_ids(ledger.database.manager()?, USER, &ids(&builder)?, &[])? {
        let mut name = display_name_of(&user)?;
        if creators.iter().any(|(known, _)| *known == name) {
            name = format!("{name} ({})", read_text(&user, "username")?);
        }
        creators.push((name, id_of(&user)?.unwrap_or_default()));
    }
    creators.sort_by(|(one, _), (other, _)| strnatcasecmp(one.as_bytes(), other.as_bytes()));
    Ok(creators)
}

/// The texts of all invoices. The databases do not search whole words in the
/// same way.
fn descriptions(ledger: &Ledger<'_>) -> Result<Vec<Description>, Thrown> {
    let mut builder = ledger.database.manager()?.create_query_builder();
    builder
        .select(["i.id", "i.comment", "c.name"].map(Into::into).into())?
        .from(INVOICE, "i", None)?
        .left_join("i.customer", "c", None, None, None)?;
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let rows = rows.filter_map(Value::as_array);
    let descriptions = rows.map(|row| {
        let value = |name: &str| row.get(&Key::from(name)).and_then(text).unwrap_or_default();
        Description {
            id: value("id").parse().unwrap_or_default(),
            texts: [value("comment"), value("name")],
        }
    });
    Ok(descriptions.collect())
}

/// What went back to the customer.
fn add_refunds(
    lines: &mut Lines,
    query: &Query,
    invoice: &Invoice,
    account: &Account,
) -> Result<(), Thrown> {
    for correction in &account.undated {
        lines.undated.add(correction)?;
    }
    let mut refunded = BTreeMap::<i64, Cents>::new();
    for refund in &account.refunds {
        let correction = &refund.correction;
        let sum = refunded.entry(correction.id()?).or_default();
        let before = *sum;
        *sum += refund.amount;
        if query.has_day(&refund.day) {
            lines.all.push(Line {
                invoice: correction.clone(),
                status: PAID.to_owned(),
                when: Some(When::Payment(refund.day.clone())),
                gross: refund.amount,
                tax: correction.tax_for(*sum)? - correction.tax_for(before)?,
                part: Part::Full,
                original: Some(invoice.clone()),
            });
        }
    }
    Ok(())
}

/// `isSettledInPeriod(…)`: if the payments in the period alone settle the
/// invoice. In the table with the months, the period is the month of the
/// payment.
fn is_settled(
    account: &Account,
    current: &Payment,
    before: Cents,
    required: Cents,
    query: &Query,
) -> bool {
    // A later payment, such as interest, is not a partial payment.
    if account.payments.len() == 1 || (required > 0 && before >= required) {
        return true;
    }
    let month = |day: &str| day.get(..7).map(str::to_owned);
    let mut paid = 0;
    for payment in &account.payments {
        let Some(day) = &payment.day else {
            return false;
        };
        let is_inside = if query.is_monthly {
            month(day) == current.day.as_deref().and_then(month)
        } else {
            query.has_day(day)
        };
        if !is_inside {
            return false;
        }
        // What comes later was not necessary.
        paid += payment.amount;
        if required > 0 && paid >= required {
            return true;
        }
    }
    true
}

/// `getOpenStatus($invoice, $query)`: the selected status for an open invoice.
fn open_status(invoice: &Invoice, query: &Query) -> Result<Option<String>, Thrown> {
    let statuses = [UNPAID.to_owned(), invoice.status()?];
    Ok(statuses.into_iter().find(|status| query.has(&[status])))
}
