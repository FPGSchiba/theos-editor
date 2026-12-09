//! The command that makes a record of a kind; its plan picks the id under the repo lock.

use theos_content::yaml::RawValue;

use super::CreateError;
use super::draft::{Drafted, draft};
use super::next_id::choose_id;
use crate::command::{Command, CommandError, Create, Plan, PlanContext, Reads};

/// A record to make: the kind and what to put into it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordRequest {
    /// The kind of the new record.
    pub kind: String,
    /// The id, used when the [`IdSource`] is [`IdSource::Given`].
    pub id: Option<String>,
    /// The title, replacing the template's.
    pub title: Option<String>,
    /// Fields to set, as `(field, value)`.
    pub fields: Vec<(String, RawValue)>,
    /// The body, replacing the template's.
    pub body: Option<String>,
}

/// Where the id of a new record comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdSource {
    /// The request's id, which must fit the id rule of the kind.
    Given,
    /// The next free number of a numbered kind (the request's id is ignored).
    NextFree,
    /// The next version of the parent the request's `map` or `concept` field names:
    /// `<parent>-v<N>`, one above the highest version number of the kind in the index (the
    /// request's id is ignored).
    NextVersion,
}

/// Makes a record of a kind. The id is chosen when the command plans, which the pipeline does
/// under the repo lock, so two writers never pick the same number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRecord {
    /// What to make.
    pub request: RecordRequest,
    /// Where the id comes from.
    pub ids: IdSource,
}

impl NewRecord {
    /// The record this command makes now, with the plan that creates it.
    pub(crate) fn plan_drafted(
        &self,
        ctx: &PlanContext<'_>,
    ) -> Result<(Drafted, Plan), CommandError> {
        let spec =
            ctx.registry()
                .kind(&self.request.kind)
                .ok_or_else(|| CreateError::UnknownKind {
                    kind: self.request.kind.clone(),
                })?;
        let id = choose_id(
            ctx.root(),
            ctx.registry(),
            ctx.index(),
            spec,
            &self.request,
            self.ids,
        )?;
        let drafted = draft(ctx.root(), ctx.registry(), ctx.index(), &self.request, &id)?;
        let create = Create {
            path: drafted.path.clone(),
            text: drafted.text.clone(),
        };
        let plan = create.plan(ctx)?;
        Ok((drafted, plan))
    }
}

impl Command for NewRecord {
    fn label(&self) -> String {
        format!("new {}", self.request.kind)
    }

    fn reads(&self) -> Reads {
        Reads::Everything
    }

    fn plan(&self, ctx: &PlanContext<'_>) -> Result<Plan, CommandError> {
        self.plan_drafted(ctx).map(|(_, plan)| plan)
    }
}

impl From<CreateError> for CommandError {
    fn from(error: CreateError) -> CommandError {
        match error {
            CreateError::Index(inner) => CommandError::Index(inner),
            other => CommandError::Create(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, TestResult};

    fn request() -> RecordRequest {
        RecordRequest {
            kind: "truth".to_owned(),
            id: None,
            title: None,
            fields: Vec::new(),
            body: None,
        }
    }

    #[test]
    fn next_id_is_chosen_in_plan() -> TestResult {
        let mut fixture = Fixture::new(&[])?;
        let mut request = request();
        request.fields = vec![("target".to_owned(), RawValue::Text("confirmed".to_owned()))];
        let command = NewRecord {
            request,
            ids: IdSource::NextFree,
        };
        let (first, _) = command.plan_drafted(&fixture.ctx())?;
        let (again, _) = command.plan_drafted(&fixture.ctx())?;
        assert_eq!(first.id, again.id);
        assert_eq!(first.id, "T-001");
        fixture.workspace_mut().run(&command)?;
        let (second, _) = command.plan_drafted(&fixture.ctx())?;
        assert_eq!(second.id, "T-002");
        Ok(())
    }
}
