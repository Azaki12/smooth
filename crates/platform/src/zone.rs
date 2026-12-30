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

/// The key Windows has for a zone: `Egypt Standard Time` for `Africa/Cairo`.
pub fn key(name: &str) -> Option<String> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    type Ask = unsafe extern "C" fn(*const u16, i32, *mut u16, i32, *mut i32) -> i32;
    let (id, mut out, mut state) = (HSTRING::from(name), [0u16; 128], 0);
    unsafe {
        let dll = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let ask: Ask = std::mem::transmute(GetProcAddress(dll, s!("ucal_getWindowsTimeZoneID"))?);
        let n = ask(id.as_ptr(), id.len() as i32, out.as_mut_ptr(), out.len() as i32, &mut state);
        // Above 0 are the errors, below it are warnings.
        (state <= 0 && n > 0 && n as usize <= out.len()).then(|| String::from_utf16_lossy(&out[..n as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zones_have_a_key() {
        for (name, is) in [("Africa/Cairo", "Egypt"), ("Europe/Berlin", "W. Europe"), ("Asia/Jerusalem", "Israel"), ("America/Winnipeg", "Central"), ("Asia/Kolkata", "India")] {
            assert_eq!(key(name), Some(format!("{is} Standard Time")), "{name}");
        }
        for no in ["", "Mars/Olympus", "x"] {
            assert_eq!(key(no), None, "{no}");
        }
    }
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
