//! The countries of a testing track: read from the Console's tracks. A country's row on the
//! Countries tab is known only by its English name, which droidless does not select by, so the
//! write is a step by hand in M6 ("Ruling (Task 16, countries)").

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::track_countries_checklist;

use super::{app_page, by_hand, names};
use crate::rpc::CONSOLE_FIX;
use crate::{Console, ConsoleTrack, Control, Operation, console_tracks};

/// The Countries tab's button that shows the countries' checkboxes.
const EDIT_COUNTRIES: Control = Control {
    name: "edit countries button",
    selectors: &[r#"[debug-id="edit-countries-button"]"#],
};

/// The officially assigned ISO 3166-1 alpha-2 codes, sorted: what a country is given as.
pub(crate) const ISO_3166: &[&str] = &[
    "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT", "AU", "AW", "AX", "AZ",
    "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN", "BO", "BQ", "BR", "BS",
    "BT", "BV", "BW", "BY", "BZ", "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL", "CM", "CN",
    "CO", "CR", "CU", "CV", "CW", "CX", "CY", "CZ", "DE", "DJ", "DK", "DM", "DO", "DZ", "EC", "EE",
    "EG", "EH", "ER", "ES", "ET", "FI", "FJ", "FK", "FM", "FO", "FR", "GA", "GB", "GD", "GE", "GF",
    "GG", "GH", "GI", "GL", "GM", "GN", "GP", "GQ", "GR", "GS", "GT", "GU", "GW", "GY", "HK", "HM",
    "HN", "HR", "HT", "HU", "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR", "IS", "IT", "JE", "JM",
    "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN", "KP", "KR", "KW", "KY", "KZ", "LA", "LB", "LC",
    "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY", "MA", "MC", "MD", "ME", "MF", "MG", "MH", "MK",
    "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT", "MU", "MV", "MW", "MX", "MY", "MZ", "NA",
    "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP", "NR", "NU", "NZ", "OM", "PA", "PE", "PF", "PG",
    "PH", "PK", "PL", "PM", "PN", "PR", "PS", "PT", "PW", "PY", "QA", "RE", "RO", "RS", "RU", "RW",
    "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM", "SN", "SO", "SR", "SS",
    "ST", "SV", "SX", "SY", "SZ", "TC", "TD", "TF", "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO",
    "TR", "TT", "TV", "TW", "TZ", "UA", "UG", "UM", "US", "UY", "UZ", "VA", "VC", "VE", "VG", "VI",
    "VN", "VU", "WF", "WS", "YE", "YT", "ZA", "ZM", "ZW",
];

/// The country codes `given`, uppercased, sorted, without repeats, once each is checked to be an
/// ISO 3166-1 code. Nothing is read: a code is checked before anything opens.
///
/// # Errors
///
/// Fails in the `usage` stage naming every code that is not one.
pub fn country_codes(given: &[String]) -> Result<Vec<String>> {
    let unknown: Vec<&str> = given
        .iter()
        .map(String::as_str)
        .filter(|code| {
            ISO_3166
                .binary_search(&code.to_ascii_uppercase().as_str())
                .is_err()
        })
        .collect();
    if !unknown.is_empty() {
        let verb = if unknown.len() == 1 {
            "is not an"
        } else {
            "are not"
        };
        let noun = if unknown.len() == 1 { "code" } else { "codes" };
        return Err(Error::new(
            Stage::Usage,
            format!(
                "{} {verb} ISO 3166-1 country {noun}",
                names(unknown.into_iter())
            ),
        )
        .with_fix("give each country as its two-letter code, such as BR or US"));
    }
    let mut codes: Vec<String> = given.iter().map(|code| code.to_ascii_uppercase()).collect();
    codes.sort();
    codes.dedup();
    Ok(codes)
}

/// The countries of one track, as ISO codes, sorted. Read only in M6: its write hands the step
/// over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countries {
    track: ConsoleTrack,
}

impl Countries {
    /// The countries of `track`, as read.
    #[must_use]
    pub fn new(track: ConsoleTrack) -> Self {
        Self { track }
    }
}

impl Operation for Countries {
    type Value = Vec<String>;
    const ID: &'static str = "web:track-countries";

    fn name(&self) -> &'static str {
        "the countries of the track"
    }

    fn page(&self, app: &str) -> String {
        app_page(
            app,
            &format!("tracks/{}?tab=countryAvailability", self.track.id),
        )
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Vec<String>> {
        let mut countries = console_tracks(console, app)?
            .into_iter()
            .find(|track| track.id == self.track.id)
            .map(|track| track.countries)
            .ok_or_else(|| {
                Error::new(
                    Stage::ConsoleShape,
                    format!(
                        "the tracks answer no longer holds the track {}",
                        self.track.name
                    ),
                )
                .with_fix(CONSOLE_FIX)
            })?;
        countries.sort();
        countries.dedup();
        Ok(countries)
    }

    /// Hands the countries over: a country's checkbox is known only by its English name.
    fn write(&self, console: &mut dyn Console, _app: &str, _want: &Vec<String>) -> Result<()> {
        Err(by_hand(
            "droidless does not set a track's countries yet; tick them in the Play Console",
            &self.checklist(Some(console.developer())),
        ))
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        track_countries_checklist(developer, &self.track.name)
    }

    fn controls(&self) -> &'static [Control] {
        &[EDIT_COUNTRIES]
    }
}

#[cfg(test)]
#[path = "countries_test.rs"]
mod tests;
