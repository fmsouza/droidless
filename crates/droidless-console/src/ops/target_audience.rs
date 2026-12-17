//! The target audience: the ages the app is for, and whether it could appeal to children.
//!
//! The page data (`targetAudienceContent:startupData`, "On the wire → Page data reads") holds the
//! chosen age groups as packed ids in `1.1`: 1 to 6 in the form's order, 5 and under to 18+ (only
//! 6, 18+, has been seen). Field `11` was 1 on the one app read, an app for adults only whose write
//! sent `"11": true`; droidless reads 1 as "does not appeal to children" and an absent field as
//! not known.
//!
//! Only the first step of the form's stepper is recorded: the age checkboxes, by position. So
//! droidless writes only an audience of 18+ that does not appeal to children (tick 18+, then Next
//! until the stepper saves); any other is the step's checklist ([`TargetAudience::writes`]). The
//! read-back catches a wrong position (exit 26).

use droidless_core::{Error, Result, Stage};
use droidless_manifest::AgeGroup;
use droidless_store::declarations::target_audience_checklist;
use droidless_store::{WebStep, WriteFailed};

use super::{app_page, by_hand, names, unwritable};
use crate::rpc::CONSOLE_FIX;
use crate::{Any, Console, Control, Operation, Rpc};

/// The page of the form, below the app's pages.
const PAGE: &str = "app-content/target-audience-content";
/// The page-data read, and the type it answers.
const STARTUP: &str = "appContent/targetAudienceContent";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.appcontent.TargetAudienceContentPageStartupData";

/// One checkbox per age group, by position among the rows that hold one (each checkbox carries
/// the `debug-id` itself, in a row of its own), youngest first, as [`AgeGroup::ALL`] lists them.
const BANDS: [Control; 6] = [
    Control {
        name: "5 and under checkbox",
        selectors: &[
            r#":nth-child(1 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
    Control {
        name: "6-8 checkbox",
        selectors: &[
            r#":nth-child(2 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
    Control {
        name: "9-12 checkbox",
        selectors: &[
            r#":nth-child(3 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
    Control {
        name: "13-15 checkbox",
        selectors: &[
            r#":nth-child(4 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
    Control {
        name: "16-17 checkbox",
        selectors: &[
            r#":nth-child(5 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
    Control {
        name: "18+ checkbox",
        selectors: &[
            r#":nth-child(6 of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
        ],
    },
];
/// The stepper's Next, which checks the step and, on the last step, saves.
const NEXT: Control = Control {
    name: "Next button",
    selectors: &[r#"[debug-id="next-button"]"#],
};
/// The form's controls: the age checkboxes, then Next.
const CONTROLS: [Control; 7] = [
    BANDS[0], BANDS[1], BANDS[2], BANDS[3], BANDS[4], BANDS[5], NEXT,
];
/// The most times Next is pressed: the stepper saves on its last step, after which Next goes.
pub(crate) const STEPS: usize = 4;

/// The ages the app is for, youngest first, and whether it could appeal to children (`None`
/// while the Console does not say).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audience {
    pub ages: Vec<AgeGroup>,
    pub appeals_to_children: Option<bool>,
}

impl Audience {
    /// What `declarations.targetAudience` of `play/app.yml` declares.
    #[must_use]
    pub fn declared(declared: &droidless_manifest::TargetAudience) -> Audience {
        let mut ages = declared.ages.clone();
        ages.sort_unstable();
        ages.dedup();
        Audience {
            ages,
            appeals_to_children: Some(declared.appeals_to_children),
        }
    }
}

/// How `play/app.yml` writes an age group.
fn label(age: AgeGroup) -> &'static str {
    match age {
        AgeGroup::FiveAndUnder => "5-",
        AgeGroup::SixToEight => "6-8",
        AgeGroup::NineToTwelve => "9-12",
        AgeGroup::ThirteenToFifteen => "13-15",
        AgeGroup::SixteenToSeventeen => "16-17",
        AgeGroup::EighteenPlus => "18+",
    }
}

/// The target audience, read from its page's data and written through its form.
#[derive(Debug, Clone, Copy, Default)]
pub struct TargetAudience;

impl TargetAudience {
    /// Whether droidless writes `want`: only 18+ that does not appeal to children, the one
    /// audience whose steps are recorded.
    #[must_use]
    pub fn writes(&self, want: &Audience) -> bool {
        want.ages == [AgeGroup::EighteenPlus] && want.appeals_to_children == Some(false)
    }

    fn shape(cause: String) -> Error {
        Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
    }
}

impl Operation for TargetAudience {
    /// `None` while the app has not answered.
    type Value = Option<Audience>;
    const ID: &'static str = "web:target-audience";

    fn name(&self) -> &'static str {
        "the target audience"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<Audience>> {
        let rpc = Rpc::startup_data(STARTUP, console.developer(), app);
        let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
        let Some(chosen) = data.message(1)? else {
            return Ok(None);
        };
        let mut ages = Vec::new();
        for id in chosen.packed_varints(1)? {
            let age = usize::try_from(id)
                .ok()
                .and_then(|id| id.checked_sub(1))
                .and_then(|index| AgeGroup::ALL.get(index));
            let Some(age) = age else {
                return Err(Self::shape(format!(
                    "the Console answered the target audience with age group {id}, which droidless has not seen"
                )));
            };
            ages.push(*age);
        }
        ages.sort_unstable();
        ages.dedup();
        let appeals_to_children = match data.varint(11) {
            None | Some(0) => None,
            Some(1) => Some(false),
            Some(other) => {
                return Err(Self::shape(format!(
                    "the Console answered the target audience's field 11 with {other}, which droidless has not seen"
                )));
            }
        };
        Ok(Some(Audience {
            ages,
            appeals_to_children,
        }))
    }

    /// Ticks 18+ alone, then presses Next while the stepper shows it, at most `STEPS` times.
    fn write(&self, console: &mut dyn Console, app: &str, want: &Option<Audience>) -> Result<()> {
        self.write_saving(console, app, want)
            .map_err(|failed| failed.error)
    }

    /// `write`, saved once the first Next was pressed: the stepper saves the ages it checked on a
    /// later Next, so a failure after the first may leave them landed.
    fn write_saving(
        &self,
        console: &mut dyn Console,
        app: &str,
        want: &Option<Audience>,
    ) -> std::result::Result<(), WriteFailed> {
        let Some(want) = want else {
            return Err(unwritable("an unanswered target audience").into());
        };
        if !self.writes(want) {
            let ages = names(want.ages.iter().map(|age| label(*age)));
            let appeal = if want.appeals_to_children == Some(true) {
                ", which could appeal to children"
            } else {
                ""
            };
            return Err(by_hand(
                &format!(
                    "droidless sets the target audience only as 18+ that does not appeal to children; set {ages}{appeal} in the Play Console"
                ),
                &self.checklist(Some(console.developer())),
            )
            .into());
        }
        console.open(&self.page(app))?;
        console.wait_for(&BANDS[5])?;
        for (control, age) in BANDS.iter().zip(AgeGroup::ALL) {
            console.set_checked(control, want.ages.contains(&age))?;
        }
        console.press(&NEXT)?;
        let after_next = |error| WriteFailed { error, saved: true };
        for _ in 1..STEPS {
            if console.present(&NEXT).map_err(after_next)?.is_none() {
                break;
            }
            console.press(&NEXT).map_err(after_next)?;
        }
        Ok(())
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        target_audience_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &CONTROLS
    }
}

#[cfg(test)]
#[path = "target_audience_test.rs"]
mod tests;
