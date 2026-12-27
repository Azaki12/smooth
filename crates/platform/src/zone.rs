//! What Windows knows about the time zones of the world, by the names the internet uses, such as `Europe/Warsaw`.
use smooth_core::date::Date;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Foundation::DateTime;
use windows::Globalization::Calendar;

/// From 1601, where Windows begins to count, to 1970.
const EPOCH: i64 = 11_644_473_600;

/// For calendars that name a zone and do not describe it: how many seconds its clocks are ahead of UTC at a moment in UTC.
pub fn known() -> impl Fn(&str, i64) -> Option<i64> {
    let clocks: RefCell<HashMap<String, Option<Calendar>>> = RefCell::default();
    move |name, utc| {
        let mut clocks = clocks.borrow_mut();
        if !clocks.contains_key(name) {
            clocks.insert(name.into(), clock(name));
        }
        ahead(clocks.get(name)?.as_ref()?, utc).ok()
    }
}
fn clock(name: &str) -> Option<Calendar> {
    let languages: windows_collections::IIterable<HSTRING> = vec![h!("en-US").clone()].into();
    Calendar::CreateCalendarWithTimeZone(&languages, h!("GregorianCalendar"), h!("24HourClock"), &HSTRING::from(name)).ok()
}
fn ahead(c: &Calendar, utc: i64) -> Result<i64> {
    c.SetDateTime(DateTime { UniversalTime: (utc + EPOCH) * 10_000_000 })?;
    let day = Date::new(c.Year()?, c.Month()? as u8, c.Day()? as u8);
    Ok(day.at((c.Hour()? * 60 + c.Minute()?) as i64) + c.Second()? as i64 - utc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clocks_elsewhere() {
        let ahead = known();
        let utc = |m, d| Date::new(2026, m, d).at(12 * 60);
        assert_eq!((ahead("America/New_York", utc(12, 24)), ahead("America/New_York", utc(7, 1))), (Some(-5 * 3600), Some(-4 * 3600)));
        assert_eq!((ahead("Europe/Warsaw", utc(1, 1)), ahead("Asia/Kolkata", utc(1, 1))), (Some(3600), Some(19800)));
        for no in ["Nowhere", "", "Mars/Olympus", "../x"] {
            assert_eq!(ahead(no, utc(1, 1)), None, "{no}");
        }
    }
}
