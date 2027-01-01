//! `Service/EngagementService.php`, `Service/RulesetCatalog.php`,
//! `Service/SchemaStatus.php` and `Service/SignatureService.php`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use imagesize::ImageType;
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::Thrown;

use crate::MIGRATIONS;
use crate::domain::rules::Ruleset;
use crate::domain::units::{domain_error, invalid_argument, key};
use crate::model::{Engagement, Signature};
use crate::store::Store;

pub(crate) const INSTALL_COMMAND: &str = "bin/console kimai:bundle:drehzettel:install";
/// The rules for a new engagement.
pub(crate) const DEFAULT_RULES: &str = "tv_ffs_2024";
/// The rules that the plugin has.
pub(crate) const PRESETS: [&str; 3] = [DEFAULT_RULES, "tv_ffs_2024_reduced", "quarter_hour"];
const MAX_SIGNATURE_BYTES: usize = 512 * 1024;

/// The rules of the plugin with this key.
pub(crate) fn preset(key: &str) -> Option<Ruleset> {
    match key {
        DEFAULT_RULES => Some(Ruleset::tv_ffs_2024()),
        "tv_ffs_2024_reduced" => Some(Ruleset::tv_ffs_2024_reduced()),
        "quarter_hour" => Some(Ruleset::quarter_hour()),
        _ => None,
    }
}

impl Store<'_> {
    /// `isCurrent()`: the database has all tables of this version.
    pub(crate) fn is_current(&self) -> Result<bool, Thrown> {
        let executed = self.migrations()?;
        let mut versions = MIGRATIONS.iter().map(|migration| migration.version);
        Ok(versions.all(|version| {
            let mut executed = executed.iter();
            executed.any(|name| name.rsplit("Version").next() == Some(version))
        }))
    }

    /// `keys()` with the names of the rules.
    pub(crate) fn rule_names(&self) -> Result<Vec<(String, String)>, Thrown> {
        let presets = PRESETS.iter();
        let presets = presets.filter_map(|key| Some(((*key).to_owned(), preset(key)?.name)));
        let mut names: Vec<_> = presets.collect();
        for custom in self.rulesets()? {
            let rules = Ruleset::from_array(&custom.rules)?;
            names.push((custom.name, rules.name));
        }
        Ok(names)
    }

    /// `get($key)` of the catalog: `None` if there are no such rules.
    pub(crate) fn ruleset(&self, key: &str) -> Result<Option<Ruleset>, Thrown> {
        if let Some(rules) = preset(key) {
            return Ok(Some(rules));
        }
        let custom = self.rules_named(key)?;
        let rules = custom.map(|custom| Ruleset::from_array(&custom.rules));
        rules.transpose()
    }

    /// `save($engagement)`: it is an error if the days are not possible.
    pub(crate) fn save_checked(&self, engagement: &mut Engagement) -> Result<(), Thrown> {
        let from = engagement.valid_from.as_str();
        let to = engagement.valid_to.as_deref();
        if engagement.ends_before(from) {
            return Err(domain_error("Engagement ends before it starts."));
        }
        let (user, project) = (engagement.user.id(), engagement.project.id);
        for other in self.engagements_in(user, project)? {
            let is_before = other.ends_before(from);
            let is_after = to.is_some_and(|to| to < other.valid_from.as_str());
            if other.id != engagement.id && !is_before && !is_after {
                let error = "Engagement overlaps an existing one for this user and project.";
                return Err(domain_error(error));
            }
        }
        self.save_engagement(engagement)
    }

    /// `activeFor($timesheet)` with the day of the record.
    pub(crate) fn active_for(
        &self,
        record: &Timesheet,
    ) -> Result<Option<(Engagement, String)>, Thrown> {
        let (Some(project), Some(user), Some(begin)) =
            (record.project()?, record.user()?, record.begin()?)
        else {
            return Ok(None);
        };
        let (Some(project), Some(user)) = (id_of(&project)?, id_of(&user)?) else {
            return Ok(None);
        };
        let day = key(&begin);
        let activity = record.activity()?;
        let activity = activity.as_ref().map(id_of).transpose()?.flatten();
        let engagement = self.active(user, project, &day)?;
        let engagement = engagement.filter(|engagement| engagement.has_activity(activity));
        Ok(engagement.map(|engagement| (engagement, day)))
    }

    /// `save($user, $bytes)` of `SignatureService`.
    pub(crate) fn save_picture(&self, user: i64, bytes: &[u8]) -> Result<(), Thrown> {
        if bytes.len() > MAX_SIGNATURE_BYTES {
            return Err(invalid_argument("Signature image is larger than 512 KB."));
        }
        let mime = match imagesize::image_type(bytes) {
            Ok(ImageType::Png) => "image/png",
            Ok(ImageType::Jpeg) => "image/jpeg",
            _ => return Err(invalid_argument("Signature must be a PNG or JPEG image.")),
        };
        if imagesize::blob_size(bytes).is_err() {
            return Err(invalid_argument("Signature must be a PNG or JPEG image."));
        }
        let signature = Signature {
            mime: mime.to_owned(),
            data: STANDARD.encode(bytes),
        };
        self.save_signature(user, &signature)
    }
}
