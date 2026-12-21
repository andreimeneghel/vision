//! Where the computer is, from Windows' location service (Wi-Fi networks nearby, GPS...): far
//! closer than the internet address, which often points to the internet provider's city.

use windows::Devices::Geolocation::Geolocator;
use windows::Foundation::TimeSpan;

/// A position found in the last half hour is good enough for the weather.
const MAXIMUM_AGE: TimeSpan = TimeSpan {
    duration: 30 * 60 * 10_000_000,
};
const TIMEOUT: TimeSpan = TimeSpan {
    duration: 10 * 10_000_000,
};

/// Latitude and longitude, or `None` when location is turned off in Windows' privacy settings
/// (for the computer or for desktop apps) or the position cannot be found. Waits up to 10 seconds.
pub fn current_position() -> Option<(f64, f64)> {
    let position = Geolocator::new()
        .ok()?
        .GetGeopositionAsyncWithAgeAndTimeout(MAXIMUM_AGE, TIMEOUT)
        .ok()?
        .join()
        .ok()?
        .Coordinate()
        .ok()?
        .Point()
        .ok()?
        .Position()
        .ok()?;
    Some((position.Latitude, position.Longitude))
}
