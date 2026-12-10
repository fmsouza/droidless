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

/// The officially assigned ISO 3166-1 alpha-2 codes, sorted, each with its English name as Google
/// spells it ("Antigua & Barbuda", as the Countries tab labels its row): what a country is given
/// as, and the name a person looks for in Play Console ("Ruling (Task 16, ISO table)").
pub(crate) const ISO_3166: &[(&str, &str)] = &[
    ("AD", "Andorra"),
    ("AE", "United Arab Emirates"),
    ("AF", "Afghanistan"),
    ("AG", "Antigua & Barbuda"),
    ("AI", "Anguilla"),
    ("AL", "Albania"),
    ("AM", "Armenia"),
    ("AO", "Angola"),
    ("AQ", "Antarctica"),
    ("AR", "Argentina"),
    ("AS", "American Samoa"),
    ("AT", "Austria"),
    ("AU", "Australia"),
    ("AW", "Aruba"),
    ("AX", "Åland Islands"),
    ("AZ", "Azerbaijan"),
    ("BA", "Bosnia & Herzegovina"),
    ("BB", "Barbados"),
    ("BD", "Bangladesh"),
    ("BE", "Belgium"),
    ("BF", "Burkina Faso"),
    ("BG", "Bulgaria"),
    ("BH", "Bahrain"),
    ("BI", "Burundi"),
    ("BJ", "Benin"),
    ("BL", "St. Barthélemy"),
    ("BM", "Bermuda"),
    ("BN", "Brunei"),
    ("BO", "Bolivia"),
    ("BQ", "Caribbean Netherlands"),
    ("BR", "Brazil"),
    ("BS", "Bahamas"),
    ("BT", "Bhutan"),
    ("BV", "Bouvet Island"),
    ("BW", "Botswana"),
    ("BY", "Belarus"),
    ("BZ", "Belize"),
    ("CA", "Canada"),
    ("CC", "Cocos (Keeling) Islands"),
    ("CD", "Congo - Kinshasa"),
    ("CF", "Central African Republic"),
    ("CG", "Congo - Brazzaville"),
    ("CH", "Switzerland"),
    ("CI", "Côte d’Ivoire"),
    ("CK", "Cook Islands"),
    ("CL", "Chile"),
    ("CM", "Cameroon"),
    ("CN", "China"),
    ("CO", "Colombia"),
    ("CR", "Costa Rica"),
    ("CU", "Cuba"),
    ("CV", "Cape Verde"),
    ("CW", "Curaçao"),
    ("CX", "Christmas Island"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DE", "Germany"),
    ("DJ", "Djibouti"),
    ("DK", "Denmark"),
    ("DM", "Dominica"),
    ("DO", "Dominican Republic"),
    ("DZ", "Algeria"),
    ("EC", "Ecuador"),
    ("EE", "Estonia"),
    ("EG", "Egypt"),
    ("EH", "Western Sahara"),
    ("ER", "Eritrea"),
    ("ES", "Spain"),
    ("ET", "Ethiopia"),
    ("FI", "Finland"),
    ("FJ", "Fiji"),
    ("FK", "Falkland Islands"),
    ("FM", "Micronesia"),
    ("FO", "Faroe Islands"),
    ("FR", "France"),
    ("GA", "Gabon"),
    ("GB", "United Kingdom"),
    ("GD", "Grenada"),
    ("GE", "Georgia"),
    ("GF", "French Guiana"),
    ("GG", "Guernsey"),
    ("GH", "Ghana"),
    ("GI", "Gibraltar"),
    ("GL", "Greenland"),
    ("GM", "Gambia"),
    ("GN", "Guinea"),
    ("GP", "Guadeloupe"),
    ("GQ", "Equatorial Guinea"),
    ("GR", "Greece"),
    ("GS", "South Georgia & South Sandwich Islands"),
    ("GT", "Guatemala"),
    ("GU", "Guam"),
    ("GW", "Guinea-Bissau"),
    ("GY", "Guyana"),
    ("HK", "Hong Kong"),
    ("HM", "Heard & McDonald Islands"),
    ("HN", "Honduras"),
    ("HR", "Croatia"),
    ("HT", "Haiti"),
    ("HU", "Hungary"),
    ("ID", "Indonesia"),
    ("IE", "Ireland"),
    ("IL", "Israel"),
    ("IM", "Isle of Man"),
    ("IN", "India"),
    ("IO", "British Indian Ocean Territory"),
    ("IQ", "Iraq"),
    ("IR", "Iran"),
    ("IS", "Iceland"),
    ("IT", "Italy"),
    ("JE", "Jersey"),
    ("JM", "Jamaica"),
    ("JO", "Jordan"),
    ("JP", "Japan"),
    ("KE", "Kenya"),
    ("KG", "Kyrgyzstan"),
    ("KH", "Cambodia"),
    ("KI", "Kiribati"),
    ("KM", "Comoros"),
    ("KN", "St. Kitts & Nevis"),
    ("KP", "North Korea"),
    ("KR", "South Korea"),
    ("KW", "Kuwait"),
    ("KY", "Cayman Islands"),
    ("KZ", "Kazakhstan"),
    ("LA", "Laos"),
    ("LB", "Lebanon"),
    ("LC", "St. Lucia"),
    ("LI", "Liechtenstein"),
    ("LK", "Sri Lanka"),
    ("LR", "Liberia"),
    ("LS", "Lesotho"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("LV", "Latvia"),
    ("LY", "Libya"),
    ("MA", "Morocco"),
    ("MC", "Monaco"),
    ("MD", "Moldova"),
    ("ME", "Montenegro"),
    ("MF", "St. Martin"),
    ("MG", "Madagascar"),
    ("MH", "Marshall Islands"),
    ("MK", "North Macedonia"),
    ("ML", "Mali"),
    ("MM", "Myanmar (Burma)"),
    ("MN", "Mongolia"),
    ("MO", "Macao"),
    ("MP", "Northern Mariana Islands"),
    ("MQ", "Martinique"),
    ("MR", "Mauritania"),
    ("MS", "Montserrat"),
    ("MT", "Malta"),
    ("MU", "Mauritius"),
    ("MV", "Maldives"),
    ("MW", "Malawi"),
    ("MX", "Mexico"),
    ("MY", "Malaysia"),
    ("MZ", "Mozambique"),
    ("NA", "Namibia"),
    ("NC", "New Caledonia"),
    ("NE", "Niger"),
    ("NF", "Norfolk Island"),
    ("NG", "Nigeria"),
    ("NI", "Nicaragua"),
    ("NL", "Netherlands"),
    ("NO", "Norway"),
    ("NP", "Nepal"),
    ("NR", "Nauru"),
    ("NU", "Niue"),
    ("NZ", "New Zealand"),
    ("OM", "Oman"),
    ("PA", "Panama"),
    ("PE", "Peru"),
    ("PF", "French Polynesia"),
    ("PG", "Papua New Guinea"),
    ("PH", "Philippines"),
    ("PK", "Pakistan"),
    ("PL", "Poland"),
    ("PM", "St. Pierre & Miquelon"),
    ("PN", "Pitcairn Islands"),
    ("PR", "Puerto Rico"),
    ("PS", "Palestinian Territories"),
    ("PT", "Portugal"),
    ("PW", "Palau"),
    ("PY", "Paraguay"),
    ("QA", "Qatar"),
    ("RE", "Réunion"),
    ("RO", "Romania"),
    ("RS", "Serbia"),
    ("RU", "Russia"),
    ("RW", "Rwanda"),
    ("SA", "Saudi Arabia"),
    ("SB", "Solomon Islands"),
    ("SC", "Seychelles"),
    ("SD", "Sudan"),
    ("SE", "Sweden"),
    ("SG", "Singapore"),
    ("SH", "St. Helena"),
    ("SI", "Slovenia"),
    ("SJ", "Svalbard & Jan Mayen"),
    ("SK", "Slovakia"),
    ("SL", "Sierra Leone"),
    ("SM", "San Marino"),
    ("SN", "Senegal"),
    ("SO", "Somalia"),
    ("SR", "Suriname"),
    ("SS", "South Sudan"),
    ("ST", "São Tomé & Príncipe"),
    ("SV", "El Salvador"),
    ("SX", "Sint Maarten"),
    ("SY", "Syria"),
    ("SZ", "Eswatini"),
    ("TC", "Turks & Caicos Islands"),
    ("TD", "Chad"),
    ("TF", "French Southern Territories"),
    ("TG", "Togo"),
    ("TH", "Thailand"),
    ("TJ", "Tajikistan"),
    ("TK", "Tokelau"),
    ("TL", "Timor-Leste"),
    ("TM", "Turkmenistan"),
    ("TN", "Tunisia"),
    ("TO", "Tonga"),
    ("TR", "Türkiye"),
    ("TT", "Trinidad & Tobago"),
    ("TV", "Tuvalu"),
    ("TW", "Taiwan"),
    ("TZ", "Tanzania"),
    ("UA", "Ukraine"),
    ("UG", "Uganda"),
    ("UM", "U.S. Outlying Islands"),
    ("US", "United States"),
    ("UY", "Uruguay"),
    ("UZ", "Uzbekistan"),
    ("VA", "Vatican City"),
    ("VC", "St. Vincent & Grenadines"),
    ("VE", "Venezuela"),
    ("VG", "British Virgin Islands"),
    ("VI", "U.S. Virgin Islands"),
    ("VN", "Vietnam"),
    ("VU", "Vanuatu"),
    ("WF", "Wallis & Futuna"),
    ("WS", "Samoa"),
    ("YE", "Yemen"),
    ("YT", "Mayotte"),
    ("ZA", "South Africa"),
    ("ZM", "Zambia"),
    ("ZW", "Zimbabwe"),
];

/// The English name of the country `code` (uppercase), as the Countries tab labels its row;
/// `None` for a code that is not an ISO 3166-1 code.
#[must_use]
pub fn country_name(code: &str) -> Option<&'static str> {
    ISO_3166
        .binary_search_by_key(&code, |(known, _)| known)
        .ok()
        .and_then(|at| ISO_3166.get(at))
        .map(|(_, name)| *name)
}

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
        .filter(|code| country_name(&code.to_ascii_uppercase()).is_none())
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
        .with_fix(
            "give each country as its two-letter code, such as BR or US; a code Play does not list passes this check, but Play Console shows no row for it",
        ));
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

    fn behind_a_press(&self) -> &'static [&'static str] {
        &["the countries' checkboxes"]
    }
}

#[cfg(test)]
#[path = "countries_test.rs"]
mod tests;
