//! Weather for the city in the settings, from Open-Meteo (https://open-meteo.com):
//! free, no account, no key. Only the city name and its coordinates are sent.
//!
//! Requests run on a background thread, every 30 minutes and whenever the settings change.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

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
}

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
    daily: DailyWeather,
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

#[derive(Deserialize)]
struct DailyWeather {
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

fn fetch_weather(agent: &ureq::Agent, city: &str, unit: TemperatureUnit) -> Result<WeatherReport> {
    let places: GeocodingResponse = agent
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query("name", city)
        .query("count", "1")
        .call()
        .context("could not reach Open-Meteo")?
        .body_mut()
        .read_json()
        .context("Open-Meteo sent an unexpected answer")?;
    let place = places
        .results
        .into_iter()
        .next()
        .with_context(|| format!("Open-Meteo does not know the city \"{city}\""))?;

    let unit_name = match unit {
        TemperatureUnit::Celsius => "celsius",
        TemperatureUnit::Fahrenheit => "fahrenheit",
    };
    let forecast: ForecastResponse = agent
        .get("https://api.open-meteo.com/v1/forecast")
        .query("latitude", place.latitude.to_string())
        .query("longitude", place.longitude.to_string())
        .query("current", "temperature_2m,apparent_temperature,weather_code,is_day")
        .query("daily", "temperature_2m_max,temperature_2m_min")
        .query("temperature_unit", unit_name)
        .query("timezone", "auto")
        .query("forecast_days", "1")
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
    })
}

/// Turns a WMO weather code (the standard Open-Meteo uses) into one of our conditions.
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
