//! Weather for the city in the settings, from Open-Meteo (https://open-meteo.com):
//! free, no account, no key. Only the city name and its coordinates are sent. With the city
//! set to "auto" (the default), the city is found from Windows' location service (rounded to
//! about 1 km, named by BigDataCloud), or else from the computer's internet address.
//!
//! Requests run on a background thread, every 30 minutes and whenever the settings change.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::platform::location;
use crate::settings::{TemperatureUnit, WeatherSettings};

const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeatherReport {
    /// City name as Open-Meteo knows it, for example "São Paulo".
    pub city: String,
    pub temperature: f64,
    pub feels_like: f64,
    pub today_high: f64,
    pub today_low: f64,
    pub condition: Condition,
    /// False between sunset and sunrise in the city: the widget shows a night sky.
    pub is_day: bool,
    /// Today's sunrise and sunset in the city's time, like "05:48", or empty if unknown.
    pub sunrise: String,
    pub sunset: String,
    /// This hour and the next ones.
    pub hours: Vec<HourForecast>,
    /// Today and the next days.
    pub days: Vec<DayForecast>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HourForecast {
    /// 0 to 23, in the city's time.
    pub hour: u8,
    pub temperature: f64,
    pub condition: Condition,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayForecast {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub high: f64,
    pub low: f64,
    pub condition: Condition,
}

/// How many hours and days the weather panel shows.
const FORECAST_HOURS: usize = 6;
const FORECAST_DAYS: usize = 6;

/// Starts the weather thread. Send the weather settings through the returned [`Sender`]
/// (at start and after every settings reload). `on_update` receives `None` when weather is
/// off (no city) and keeps the last report when a request fails.
pub fn start_watching(on_update: impl Fn(Option<WeatherReport>) + Send + 'static) -> Sender<WeatherSettings> {
    let (settings_sender, settings_receiver) = mpsc::channel::<WeatherSettings>();

    thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build()
            .into();
        // Wait for the first settings before doing anything.
        let Ok(mut settings) = settings_receiver.recv() else {
            return;
        };

        loop {
            match &settings.city {
                None => on_update(None),
                Some(city) => match fetch_weather(&agent, city, settings.temperature_unit) {
                    Ok(report) => on_update(Some(report)),
                    Err(error) => eprintln!("Weather not updated: {error:#}"),
                },
            }

            match settings_receiver.recv_timeout(REFRESH_INTERVAL) {
                Ok(new_settings) => settings = new_settings,
                Err(RecvTimeoutError::Timeout) => {}
                // The app is closing.
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });

    settings_sender
}

#[derive(Deserialize)]
struct GeocodingResponse {
    #[serde(default)]
    results: Vec<Place>,
}

#[derive(Deserialize)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct ForecastResponse {
    current: CurrentWeather,
    hourly: HourlyWeather,
    daily: DailyWeather,
}

/// Lists with one value per hour; `time` is like "2026-12-10T19:00", in the city's time.
#[derive(Deserialize)]
struct HourlyWeather {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<u8>,
}

#[derive(Deserialize)]
struct CurrentWeather {
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: u8,
    /// 1 during the day, 0 at night.
    #[serde(default = "one")]
    is_day: u8,
}

fn one() -> u8 {
    1
}

/// Lists with one value per day; `time` is like "2026-12-10".
#[derive(Deserialize)]
struct DailyWeather {
    time: Vec<String>,
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    /// Like "2026-12-21T05:48", in the city's time.
    #[serde(default)]
    sunrise: Vec<String>,
    #[serde(default)]
    sunset: Vec<String>,
}

/// The city setting that asks Vision to find where the computer is, instead of a fixed city.
const AUTOMATIC: &str = "auto";

#[derive(Deserialize)]
struct IpLocation {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    city: String,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

/// Where the computer is: from the system's location service when it can tell (the internet
/// address often points to the provider's city, hundreds of kilometers away), else from the
/// internet address.
fn locate_computer(agent: &ureq::Agent) -> Result<Place> {
    let Some((latitude, longitude)) = location::current_position() else {
        return locate_by_internet_address(agent);
    };
    // About 1 km: plenty for the weather, without giving away the street.
    let round = |degrees: f64| (degrees * 100.0).round() / 100.0;
    let (latitude, longitude) = (round(latitude), round(longitude));
    let name = name_of_position(agent, latitude, longitude).unwrap_or_else(|error| {
        eprintln!("City name not found: {error:#}");
        "—".to_string()
    });
    Ok(Place {
        name,
        latitude,
        longitude,
    })
}

#[derive(Deserialize)]
struct ReverseGeocoding {
    #[serde(default)]
    city: String,
    #[serde(default)]
    locality: String,
}

/// The city at a position, in Vision's language (BigDataCloud: free, no account, HTTPS).
fn name_of_position(agent: &ureq::Agent, latitude: f64, longitude: f64) -> Result<String> {
    let place: ReverseGeocoding = agent
        .get("https://api.bigdatacloud.net/data/reverse-geocode-client")
        .query("latitude", latitude.to_string())
        .query("longitude", longitude.to_string())
        .query("localityLanguage", crate::language::current().code)
        .call()
        .context("could not reach the place name service")?
        .body_mut()
        .read_json()
        .context("the place name service sent an unexpected answer")?;
    [place.city, place.locality]
        .into_iter()
        .find(|name| !name.is_empty())
        .context("no city at this position")
}

/// Where the computer is, from its internet address (ipwho.is: free, no account, HTTPS).
/// Only the address of the connection is seen by the service, as in any web request.
fn locate_by_internet_address(agent: &ureq::Agent) -> Result<Place> {
    let location: IpLocation = agent
        .get("https://ipwho.is/")
        .query("fields", "success,city,latitude,longitude")
        .call()
        .context("could not find where this computer is")?
        .body_mut()
        .read_json()
        .context("the location service sent an unexpected answer")?;
    match (location.success, location.latitude, location.longitude) {
        (true, Some(latitude), Some(longitude)) => Ok(Place {
            name: if location.city.is_empty() {
                "—".to_string()
            } else {
                location.city
            },
            latitude,
            longitude,
        }),
        _ => anyhow::bail!("the location service could not tell where this computer is"),
    }
}

fn fetch_weather(agent: &ureq::Agent, city: &str, unit: TemperatureUnit) -> Result<WeatherReport> {
    let place = if city.trim().eq_ignore_ascii_case(AUTOMATIC) {
        locate_computer(agent)?
    } else {
        let places: GeocodingResponse = agent
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query("name", city)
            .query("count", "1")
            .call()
            .context("could not reach Open-Meteo")?
            .body_mut()
            .read_json()
            .context("Open-Meteo sent an unexpected answer")?;
        places
            .results
            .into_iter()
            .next()
            .with_context(|| format!("Open-Meteo does not know the city \"{city}\""))?
    };

    let unit_name = match unit {
        TemperatureUnit::Celsius => "celsius",
        TemperatureUnit::Fahrenheit => "fahrenheit",
    };
    let forecast: ForecastResponse = agent
        .get("https://api.open-meteo.com/v1/forecast")
        .query("latitude", place.latitude.to_string())
        .query("longitude", place.longitude.to_string())
        .query("current", "temperature_2m,apparent_temperature,weather_code,is_day")
        .query("hourly", "temperature_2m,weather_code")
        .query(
            "daily",
            "weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset",
        )
        .query("temperature_unit", unit_name)
        .query("timezone", "auto")
        .query("forecast_days", FORECAST_DAYS.to_string())
        // Hourly values start at the current hour.
        .query("forecast_hours", FORECAST_HOURS.to_string())
        .call()
        .context("could not reach Open-Meteo")?
        .body_mut()
        .read_json()
        .context("Open-Meteo sent an unexpected answer")?;

    Ok(WeatherReport {
        city: place.name,
        temperature: forecast.current.temperature_2m,
        feels_like: forecast.current.apparent_temperature,
        today_high: forecast.daily.temperature_2m_max.first().copied().unwrap_or_default(),
        today_low: forecast.daily.temperature_2m_min.first().copied().unwrap_or_default(),
        condition: condition_for_code(forecast.current.weather_code),
        is_day: forecast.current.is_day != 0,
        sunrise: forecast
            .daily
            .sunrise
            .first()
            .map(|time| clock_time(time))
            .unwrap_or_default(),
        sunset: forecast
            .daily
            .sunset
            .first()
            .map(|time| clock_time(time))
            .unwrap_or_default(),
        hours: hours_of(&forecast.hourly),
        days: days_of(&forecast.daily),
    })
}

fn hours_of(hourly: &HourlyWeather) -> Vec<HourForecast> {
    hourly
        .time
        .iter()
        .zip(&hourly.temperature_2m)
        .zip(&hourly.weather_code)
        .filter_map(|((time, temperature), code)| {
            // "2026-12-10T19:00" -> 19
            let hour = time.get(11..13)?.parse().ok()?;
            Some(HourForecast {
                hour,
                temperature: *temperature,
                condition: condition_for_code(*code),
            })
        })
        .take(FORECAST_HOURS)
        .collect()
}

fn days_of(daily: &DailyWeather) -> Vec<DayForecast> {
    daily
        .time
        .iter()
        .zip(&daily.weather_code)
        .zip(daily.temperature_2m_max.iter().zip(&daily.temperature_2m_min))
        .filter_map(|((date, code), (high, low))| {
            // "2026-12-10" -> 2026, 12, 10
            let mut parts = date.split('-').map(str::parse::<u16>);
            let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) = (parts.next(), parts.next(), parts.next()) else {
                return None;
            };
            Some(DayForecast {
                year,
                month,
                day,
                high: *high,
                low: *low,
                condition: condition_for_code(*code),
            })
        })
        .take(FORECAST_DAYS)
        .collect()
}

/// Turns a WMO weather code (the standard Open-Meteo uses) into one of our conditions.
/// "2026-12-21T05:48" -> "05:48".
fn clock_time(date_and_time: &str) -> String {
    date_and_time
        .split_once('T')
        .map(|(_, time)| time.chars().take(5).collect())
        .unwrap_or_default()
}

/// Code list: https://open-meteo.com/en/docs (section "WMO Weather interpretation codes").
fn condition_for_code(code: u8) -> Condition {
    match code {
        0 => Condition::Clear,
        1 | 2 => Condition::PartlyCloudy,
        45 | 48 => Condition::Fog,
        51..=57 => Condition::Drizzle,
        61..=67 | 80..=82 => Condition::Rain,
        71..=77 | 85 | 86 => Condition::Snow,
        95..=99 => Condition::Storm,
        _ => Condition::Cloudy,
    }
}

/// 28.6 -> "29°".
pub fn format_temperature(degrees: f64) -> String {
    // Converting to a whole number avoids showing "-0°" for values like -0.2.
    format!("{}°", degrees.round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_hours_and_days_of_a_forecast() {
        let hourly = HourlyWeather {
            time: vec!["2026-12-10T19:00".into(), "2026-12-10T20:00".into()],
            temperature_2m: vec![14.2, 13.8],
            weather_code: vec![0, 61],
        };
        let hours = hours_of(&hourly);
        assert_eq!(hours.iter().map(|hour| hour.hour).collect::<Vec<_>>(), [19, 20]);
        assert_eq!(hours[1].condition, Condition::Rain);

        let daily = DailyWeather {
            time: vec!["2026-12-10".into(), "not a date".into()],
            weather_code: vec![3, 0],
            temperature_2m_max: vec![17.0, 18.0],
            temperature_2m_min: vec![9.0, 10.0],
            sunrise: Vec::new(),
            sunset: Vec::new(),
        };
        let days = days_of(&daily);
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].year, days[0].month, days[0].day), (2026, 12, 10));
        assert_eq!(days[0].condition, Condition::Cloudy);
    }

    #[test]
    fn sunrise_and_sunset_keep_only_the_time() {
        assert_eq!(clock_time("2026-12-21T05:48"), "05:48");
        assert_eq!(clock_time("not a time"), "");
    }

    #[test]
    fn weather_codes_map_to_conditions() {
        assert_eq!(condition_for_code(0), Condition::Clear);
        assert_eq!(condition_for_code(2), Condition::PartlyCloudy);
        assert_eq!(condition_for_code(3), Condition::Cloudy);
        assert_eq!(condition_for_code(63), Condition::Rain);
        assert_eq!(condition_for_code(81), Condition::Rain);
        assert_eq!(condition_for_code(73), Condition::Snow);
        assert_eq!(condition_for_code(95), Condition::Storm);
    }

    #[test]
    fn temperatures_are_rounded() {
        assert_eq!(format_temperature(28.6), "29°");
        assert_eq!(format_temperature(-0.2), "0°");
    }
}
