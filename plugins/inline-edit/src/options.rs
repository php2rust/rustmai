//! `Service/BookingOptions.php`: the projects, activities and tags that the
//! user can select.

use kimai_rs::doctrine::entity::{id_of, read_text, write};
use kimai_rs::doctrine::mapping::TAG;
use kimai_rs::repository::tag;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

use crate::choices::{Choices, by_customer, fits, permits_global_activities, related_id, with_id};
use crate::quick_creator::Failure;

/// The most new tags of one change.
const MOST_NEW_TAGS: usize = 20;

/// What the user can select.
pub(crate) struct Options<'a> {
    pub(crate) services: &'a Services,
    pub(crate) choices: &'a Choices<'a>,
}

impl Options<'_> {
    fn can_create_tags(&self) -> Result<bool, Throwable> {
        self.services.is_granted("create_tag")
    }

    /// `describe($user)`.
    pub(crate) fn describe(&self) -> Result<PhpArray, Failure> {
        let projects = self.choices.projects()?;
        let customers = by_customer(&projects, |project| {
            Ok(php_array![
                "id" => id_of(project)?.unwrap_or_default(),
                "name" => read_text(project, "name")?,
                "globalActivities" => permits_global_activities(project)?,
            ])
        })?;
        let activities = self.choices.activities(&projects)?;
        let activities = activities.iter().map(|activity| {
            Ok(Value::Array(php_array![
                "id" => id_of(activity)?.unwrap_or_default(),
                "name" => read_text(activity, "name")?,
                "projectId" => related_id(activity, "project")?.unwrap_or_default(),
            ]))
        });
        let activities = activities.collect::<Result<Vec<_>, Thrown>>()?;
        let tags = tag::visible(self.services.database.manager()?, None)?;
        let tags = tags.iter().map(|tag| Ok(read_text(tag, "name")?.into()));
        let tags = tags.collect::<Result<Vec<Value>, Thrown>>()?;
        Ok(php_array![
            "customers" => customers,
            "activities" => PhpArray::list(activities),
            "tags" => PhpArray::list(tags),
            "canCreateTags" => self.can_create_tags()?,
        ])
    }

    /// `findActivity($user, $id, $project)`.
    pub(crate) fn activity(&self, id: i64, project: &Object) -> Result<Option<Object>, Thrown> {
        let activities = self.choices.activities(std::slice::from_ref(project))?;
        match with_id(activities, id)? {
            Some(activity) if fits(&activity, project)? => Ok(Some(activity)),
            _ => Ok(None),
        }
    }

    /// `findOrCreateTags($names)`: a new tag is stored with the record, so
    /// that a refused change leaves no tag.
    pub(crate) fn tags(&self, names: &[String]) -> Result<Vec<Object>, Failure> {
        let can_create = self.can_create_tags()?;
        let (mut tags, mut created, mut is_missing) = (Vec::new(), 0, false);
        for name in names {
            let repository = self.services.database.manager()?.get_repository(TAG)?;
            let criteria = php_array!["name" => name.as_str()];
            if let Some(known) = run_now(repository.find_one_by(&criteria, None))? {
                tags.push(known);
            } else if can_create {
                created += 1;
                if created > MOST_NEW_TAGS {
                    return Err(Failure::Refused("inline_edit.too_many_tags"));
                }
                let tag = construct(TAG, &[])?;
                write(&tag, "name", name.as_str().into())?;
                tags.push(tag);
            } else {
                is_missing = true;
            }
        }
        if is_missing {
            return Err(Failure::Refused("inline_edit.unknown_tags"));
        }
        Ok(tags)
    }
}
