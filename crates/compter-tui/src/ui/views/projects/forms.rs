//! Building each form (prefilled when editing) and turning a submitted form into a saved change

use chrono::{Local, NaiveDate};

use super::{FormKind, ProjectsView};

use crate::ui::form::{Field, Form, parse};
use crate::ui::view::Notice;
use crate::ui::views::payment::submit_payment;
use crate::ui::views::project_form::{project_draft, project_form};
use crate::ui::widgets::duration;
use compter_core::domain::{
    Currency, ExchangeRate, MAX_ENTRY_MINUTES, Milestone, Project, TimeEntry,
};
use compter_core::services::MilestoneDraft;
use compter_core::storage::Repository;

mod milestone_field {
    pub const NAME: usize = 0;
    pub const DUE: usize = 1;
    /// Present on fixed-price projects only
    pub const AMOUNT: usize = 2;
}

mod time_field {
    pub const DATE: usize = 0;
    pub const TIME: usize = 1;
    pub const NOTE: usize = 2;
}

impl<R: Repository> ProjectsView<R> {
    /// The form for `kind`; `None` when it needs a selected project or milestone that isn't there
    pub(super) fn build_form(&self, kind: &FormKind) -> Option<Form> {
        let project = self.selected.as_ref();
        let hourly = project.is_some_and(|p| p.billing().rate().is_some());
        Some(match *kind {
            FormKind::NewProject => {
                // A broken or missing profile only loses the default; INR is always valid
                let currency = self
                    .invoices
                    .profile()
                    .ok()
                    .flatten()
                    .map_or(Currency::Inr, |p| p.currency());
                project_form("New project", None, currency)
            }
            FormKind::EditProject => {
                let project = project?;
                project_form("Edit project", Some(project), project.currency())
            }
            FormKind::AddMilestone => {
                project?;
                milestone_form("Add milestone", hourly, None)
            }
            FormKind::EditMilestone(index) => {
                let milestone = project?.milestones().get(index)?;
                milestone_form("Edit milestone", hourly, Some(milestone))
            }
            FormKind::LogTime(index) => {
                project?.milestones().get(index)?;
                time_form()
            }
            FormKind::Search => self.filter.form("project or client name"),
            FormKind::MilestoneSearch => {
                project?;
                self.milestone_filter.form("milestone name or amount")
            }
            // Built from the stored invoice by `open_payment`, and by `start_issue`
            FormKind::Payment(_) | FormKind::Issue(..) => return None,
        })
    }

    /// Save the form's change; on `Err` the message is shown in the still-open form
    pub(super) fn submit(&mut self, kind: &FormKind, form: &Form) -> Result<Notice, String> {
        let today = Local::now().date_naive();
        let id = self.selected.as_ref().map(Project::id);
        let hourly = self
            .selected
            .as_ref()
            .is_some_and(|p| p.billing().rate().is_some());
        let no_project = || "No project is selected".to_owned();

        // A new milestone is selected wherever the sort lists it
        let mut added = None;
        let (project, notice) = match kind.clone() {
            FormKind::NewProject => {
                let project = self.service.create(project_draft(form)?).map_err(fail)?;
                (project, Notice::success("Project created"))
            }
            FormKind::EditProject => {
                let id = id.ok_or_else(no_project)?;
                let project = self
                    .service
                    .update_details(id, project_draft(form)?)
                    .map_err(fail)?;
                (project, Notice::success("Project saved"))
            }
            FormKind::AddMilestone => {
                let id = id.ok_or_else(no_project)?;
                let draft = milestone_draft(form, hourly, today)?;
                let project = self.service.add_milestone(id, draft).map_err(fail)?;
                added = project.milestones().last().map(Milestone::id);
                (project, Notice::success("Milestone added"))
            }
            FormKind::EditMilestone(index) => {
                let id = id.ok_or_else(no_project)?;
                let draft = milestone_draft(form, hourly, today)?;
                let project = self
                    .service
                    .edit_milestone(id, index, draft)
                    .map_err(fail)?;
                (project, Notice::success("Milestone saved"))
            }
            FormKind::LogTime(index) => {
                let id = id.ok_or_else(no_project)?;
                let entry = time_entry(form, today)?;
                let logged = format!("Logged {}", duration(entry.minutes()));
                let project = self.service.log_time(id, index, entry).map_err(fail)?;
                let name = project.milestones().get(index).map_or("", Milestone::name);
                let notice = Notice::success(format!("{logged} on {name}"));
                (project, notice)
            }
            // Opens the confirm; nothing changes until it is answered
            FormKind::Issue(id, milestones) => {
                let discount = parse::discount(form.value(issue::DISCOUNT))?;
                let foreign = self
                    .selected
                    .as_ref()
                    .is_some_and(|p| !p.currency().is_inr());
                let rate = if foreign {
                    let rate = parse::money(form.value(issue::RATE))?;
                    Some(ExchangeRate::new(rate).map_err(fail)?)
                } else {
                    None
                };
                self.preview_issue(id, milestones, rate, discount)?;
                return Ok(Notice::info("Check the invoice before issuing it"));
            }
            FormKind::Search => return self.search(form),
            FormKind::MilestoneSearch => return self.search_milestones(form),
            FormKind::Payment(number) => {
                let notice = submit_payment(&mut self.invoices, &number, form)?;
                let id = id.ok_or_else(no_project)?;
                (self.service.load(id).map_err(fail)?, notice)
            }
        };
        // A project made while only archived ones are listed goes back to the list to show it
        self.archived_only &= project.is_archived();
        self.refresh(Some(project)).map_err(fail)?;
        if let Some(added) = added {
            self.select_milestone(added);
        }
        Ok(notice)
    }
}

fn fail(error: impl ToString) -> String {
    error.to_string()
}

/// Fields of the form asked before invoicing
mod issue {
    pub const DISCOUNT: usize = 0;
    /// Only for a project billed in a foreign currency
    pub const RATE: usize = 1;
}

/// Asked before invoicing: a discount off the total before GST, and the day's exchange rate
/// for a project billed in a foreign currency
pub(super) fn issue_form(currency: Currency) -> Form {
    let mut fields = vec![Field::text("Discount", "e.g. 5000 or 10%; blank for none")];
    if !currency.is_inr() {
        let hint = format!("rupees per {currency} today, e.g. RBI reference rate");
        fields.push(Field::text("₹ per unit", hint));
    }
    Form::new("Invoice", fields)
}

fn milestone_form(title: &'static str, hourly: bool, existing: Option<&Milestone>) -> Form {
    let mut fields = vec![
        Field::text("Name", "e.g. Design").with_value(existing.map_or("", Milestone::name)),
        Field::text("Due date", "YYYY-MM-DD, blank for today").with_value(
            existing
                .map(|m| m.due_date().to_string())
                .unwrap_or_default(),
        ),
    ];
    if !hourly {
        fields.push(
            Field::text("Amount", "e.g. 50,000")
                .with_value(existing.map(|m| m.amount().to_string()).unwrap_or_default()),
        );
    }
    Form::new(title, fields)
}

fn milestone_draft(form: &Form, hourly: bool, today: NaiveDate) -> Result<MilestoneDraft, String> {
    use milestone_field::{AMOUNT, DUE, NAME};

    let amount = if hourly {
        None
    } else {
        Some(parse::money(form.value(AMOUNT))?)
    };
    Ok(MilestoneDraft {
        name: form.value(NAME).trim().to_owned(),
        due_date: parse::date_or(form.value(DUE), today)?,
        amount,
    })
}

fn time_form() -> Form {
    Form::new(
        "Log time",
        vec![
            Field::text("Date", "YYYY-MM-DD, blank for today"),
            Field::text("Time", "1h30m, 45m, 1:30 or 1.5 (hours)").with_preview(describe_time),
            Field::text("Note", "what you worked on"),
        ],
    )
}

/// Live read-back of the time field, so `90` (hours) is never mistaken for minutes
fn describe_time(input: &str) -> String {
    match parse::duration_minutes(input) {
        Ok(minutes) if minutes > MAX_ENTRY_MINUTES => "over 24h: split by day".to_owned(),
        Ok(minutes) => format!("= {}", duration(minutes)),
        Err(error) => error.to_owned(),
    }
}

fn time_entry(form: &Form, today: NaiveDate) -> Result<TimeEntry, String> {
    use time_field::{DATE, NOTE, TIME};

    let date = parse::date_or(form.value(DATE), today)?;
    let minutes = parse::duration_minutes(form.value(TIME))?;
    TimeEntry::new(date, minutes, form.value(NOTE).trim()).map_err(fail)
}
