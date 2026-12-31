//! Daty w czasie lokalnym.

/// "16 sie 2026, 09:10" skrócone: dziś 09:10 / wczoraj 18:02 / 12.12 09:15
pub fn when(secs: u64) -> String {
    let off = tz_offset();
    let now = now() as i64 + off;
    let s = secs as i64 + off;
    let (d, hm) = (s.div_euclid(86400), format!("{:02}:{:02}", s.rem_euclid(86400) / 3600, s.rem_euclid(3600) / 60));
    match now.div_euclid(86400) - d {
        0 => trf!("dziś {hm}", "today {hm}"),
        1 => trf!("wczoraj {hm}", "yesterday {hm}"),
        _ => {
            let (_, m, d) = civil(d);
            if px_core::lang::en() {
                format!("{d} {} {hm}", month(m))
            } else {
                format!("{d}.{m:02} {hm}")
            }
        }
    }
}
/// Sama godzina, „14:32”.
pub fn clock(secs: u64) -> String {
    let s = (secs as i64 + tz_offset()).rem_euclid(86400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}
pub fn date(secs: u64) -> String {
    let (y, m, d) = civil((secs as i64 + tz_offset()).div_euclid(86400));
    if px_core::lang::en() {
        format!("{d} {} {y}", month(m))
    } else {
        format!("{d:02}.{m:02}.{y}")
    }
}
fn month(m: u32) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1]
}
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
pub(crate) fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
/// Przesunięcie strefy w sekundach (z czasem letnim). ponytail: jedno dla wszystkich dat, o godzinę nie ta w drugiej połowie roku.
fn tz_offset() -> i64 {
    static O: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *O.get_or_init(|| {
        #[repr(C)]
        struct Tz {
            bias: i32,
            sname: [u16; 32],
            sd: [u16; 8],
            sbias: i32,
            dname: [u16; 32],
            dd: [u16; 8],
            dbias: i32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetTimeZoneInformation(t: *mut Tz) -> u32;
        }
        let mut z: Tz = unsafe { std::mem::zeroed() };
        let k = unsafe { GetTimeZoneInformation(&mut z) };
        -60 * (z.bias + if k == 2 { z.dbias } else { z.sbias }) as i64
    })
}
