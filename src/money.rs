//! Currencies: units whose size is today's exchange rate. The rates come from currency-api
//! (CC0, github.com/fawazahmed0/exchange-api), only when a sheet needs one, and are never kept
//! on the disk: without a connection there is no conversion. Only the whole table is asked for,
//! so nothing of the sheet leaves the computer.
use crate::{
    expr::Ex,
    num::{self, Num},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap},
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SOURCES: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/eur.min.json",
    "https://latest.currency-api.pages.dev/v1/currencies/eur.min.json",
];
/// The common ones by name, then the others.
const NAMED: &[(&str, &str)] = &[
    ("EUR", "euro"), ("USD", "US dollar"), ("RUB", "Russian ruble"), ("GBP", "British pound"), ("CHF", "Swiss franc"), ("JPY", "Japanese yen"), ("CNY", "Chinese yuan"),
    ("AED", "UAE dirham"), ("AMD", "Armenian dram"), ("ARS", "Argentine peso"), ("AUD", "Australian dollar"), ("AZN", "Azerbaijani manat"), ("BRL", "Brazilian real"), ("BYN", "Belarusian ruble"),
    ("CAD", "Canadian dollar"), ("CZK", "Czech koruna"), ("DKK", "Danish krone"), ("EGP", "Egyptian pound"), ("GEL", "Georgian lari"), ("HKD", "Hong Kong dollar"), ("HUF", "Hungarian forint"),
    ("IDR", "Indonesian rupiah"), ("ILS", "Israeli shekel"), ("INR", "Indian rupee"), ("ISK", "Icelandic krona"), ("KGS", "Kyrgyz som"), ("KRW", "South Korean won"), ("KZT", "Kazakh tenge"),
    ("MDL", "Moldovan leu"), ("MXN", "Mexican peso"), ("NOK", "Norwegian krone"), ("NZD", "New Zealand dollar"), ("PLN", "Polish zloty"), ("RON", "Romanian leu"), ("RSD", "Serbian dinar"),
    ("SEK", "Swedish krona"), ("SGD", "Singapore dollar"), ("THB", "Thai baht"), ("TJS", "Tajik somoni"), ("TRY", "Turkish lira"), ("UAH", "Ukrainian hryvnia"), ("UZS", "Uzbek som"), ("ZAR", "South African rand"),
];
const OTHERS: &str = "AFN ALL ANG AOA AWG BAM BBD BDT BGN BHD BIF BMD BND BOB BSD BTN BWP BZD CDF CLP CNH COP CRC CUP CVE DJF DOP DZD ERN ETB FJD FKP GGP GHS GIP GMD GNF GTQ GYD HNL HTG IMP IQD IRR JEP JMD JOD KES KHR KMF KWD KYD LAK LBP LKR LRD LSL LYD MAD MGA MKD MMK MNT MOP MRU MUR MVR MWK MYR MZN NAD NGN NIO NPR OMR PAB PEN PGK PHP PKR PYG QAR RWF SAR SBD SCR SHP SLE SOS SRD STN SVC SZL TMT TND TOP TTD TVD TWD TZS UGX UYU VES VND VUV WST XAF XCD XOF XPF YER ZMW";
const SMALL: &[(&str, &str)] = &[("eur", "EUR"), ("usd", "USD"), ("rub", "RUB"), ("rur", "RUB"), ("RUR", "RUB"), ("gbp", "GBP"), ("chf", "CHF"), ("jpy", "JPY"), ("cny", "CNY")];

/// The code behind a name: `RUR` is `RUB` today.
pub fn code(name: &str) -> Option<&'static str> {
    if name.len() != 3 { return None }
    SMALL.iter().find(|s| s.0 == name).map(|s| s.1)
        .or_else(|| NAMED.iter().find(|n| n.0 == name).map(|n| n.0))
        .or_else(|| OTHERS.split(' ').find(|o| *o == name))
}
pub fn long_name(name: &str) -> &'static str {
    code(name).and_then(|c| NAMED.iter().find(|n| n.0 == c)).map_or("", |n| n.1)
}
/// All codes, the common ones first.
pub fn all() -> impl Iterator<Item = &'static str> {
    NAMED.iter().map(|n| n.0).chain(OTHERS.split(' '))
}

/// How much of each currency is one euro, on a day.
#[derive(Debug, PartialEq)]
pub struct Rates {
    pub date: String,
    per_euro: HashMap<String, String>,
    got: SystemTime,
}
pub type Known = Option<Result<Rc<Rates>, String>>;
fn today() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86400)
}
/// Days since 1970 of a date such as 2026-12-30.
fn day(date: &str) -> Option<i64> {
    let p: Vec<i64> = date.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = p[..] else { return None };
    // Years that begin in March end with the leap day.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719468)
}
impl Rates {
    pub fn read(text: &[u8]) -> Option<Rates> {
        let v: serde_json::Value = serde_json::from_slice(text).ok()?;
        let date = v.get("date")?.as_str()?.to_string();
        day(&date)?;
        let per_euro: HashMap<String, String> = v.get("eur")?.as_object()?.iter()
            .filter(|(_, v)| v.as_f64().is_some_and(|x| x > 0.0))
            .map(|(k, v)| (k.to_uppercase(), v.to_string())).collect();
        per_euro.contains_key("USD").then_some(Rates { date, per_euro, got: SystemTime::now() })
    }
    /// Of today; or just looked up, while the source has nothing newer.
    pub fn fresh(&self) -> bool {
        day(&self.date).is_some_and(|d| d >= today()) || self.got.elapsed().is_ok_and(|t| t < Duration::from_secs(3600))
    }
}

thread_local! {
    /// The currency that counts as 1 in this sheet: its first.
    static BASE: Cell<&'static str> = const { Cell::new("EUR") };
    static RATES: RefCell<Known> = const { RefCell::new(None) };
    /// Whether a rate was asked for: in this sheet, and in this line without an answer.
    static USED: Cell<bool> = const { Cell::new(false) };
    static MISSED: Cell<bool> = const { Cell::new(false) };
}
/// Before a sheet is worked out.
pub fn begin<'a>(lines: impl Iterator<Item = &'a str>, rates: &Known) {
    let first = lines.flat_map(|l| l.split(|c: char| !c.is_alphanumeric() && !"€£₽$".contains(c)))
        .find_map(|w| {
            let w = w.trim_start_matches(|c: char| c.is_ascii_digit());
            code(w).or_else(|| if w == "$" { Some("USD") } else { w.chars().next().filter(|c| w.len() == c.len_utf8()).and_then(sign) })
        });
    BASE.set(first.unwrap_or("EUR"));
    RATES.with(|r| r.borrow_mut().clone_from(rates));
    USED.set(false);
    MISSED.set(false);
}
pub fn sign(c: char) -> Option<&'static str> {
    match c { '€' => Some("EUR"), '£' => Some("GBP"), '₽' => Some("RUB"), _ => None }
}
pub fn base() -> &'static str {
    BASE.get()
}
pub fn used() -> bool {
    USED.get()
}
/// Whether the line just worked out lacks a rate; asking clears it.
pub fn missed() -> bool {
    MISSED.replace(false)
}
/// Value in the first currency of the sheet, which needs no rate itself.
pub fn factor(name: &str) -> Option<Num> {
    let code = code(name)?;
    if code == base() { return Some(num::int(1)) }
    USED.set(true);
    RATES.with(|r| {
        let r = r.borrow();
        let Some(Ok(r)) = &*r else { MISSED.set(true); return None };
        Some(num::div(&num::parse(r.per_euro.get(base())?), &num::parse(r.per_euro.get(code)?)))
    })
}
/// The same as a fraction for Maxima.
pub fn exact(name: &str) -> Option<String> {
    let code = code(name)?;
    if code == base() { return Some("1".into()) }
    factor(name)?;
    RATES.with(|r| match &*r.borrow() {
        Some(Ok(r)) => Some(format!("({}/{})", crate::expr::rational(r.per_euro.get(base())?), crate::expr::rational(r.per_euro.get(code)?))),
        _ => None,
    })
}
/// The first currency of a unit such as EUR/h.
pub fn unit_in(e: &Ex) -> Option<Ex> {
    match e {
        Ex::Unit(u) => code(u).map(|_| e.clone()),
        e => e.parts().into_iter().find_map(unit_in),
    }
}
/// Currencies in an expression, also behind the names in it.
pub fn inside(e: &Ex, out: &mut BTreeSet<&'static str>) {
    e.each(&mut |e| match e {
        Ex::Unit(u) => out.extend(code(u)),
        Ex::Val(q, e) => {
            if let Some(s) = &q.shown { inside(&s.label, out) }
            inside(e, out);
        }
        _ => {}
    });
}

/// Asks for the rates of today; waits for the answer, so not on the main thread.
pub fn fetch() -> Result<Rates, String> {
    let mut best: Option<Rates> = None;
    let mut trouble = String::new();
    #[cfg(debug_assertions)]
    let test = std::env::var("NUMOGRAM_RATES").ok();
    #[cfg(not(debug_assertions))]
    let test: Option<String> = None;
    for source in test.as_deref().map_or(SOURCES.to_vec(), |t| vec![t]) {
        match get(source).and_then(|t| Rates::read(&t).ok_or("The exchange rates could not be read".into())) {
            Ok(r) if day(&r.date) >= Some(today()) => return Ok(r),
            Ok(r) => if best.as_ref().is_none_or(|b| day(&b.date) < day(&r.date)) { best = Some(r) },
            Err(e) => trouble = e,
        }
    }
    match best {
        // Shortly after midnight the rates of the new day are not out yet.
        Some(r) if day(&r.date) >= Some(today() - 1) => Ok(r),
        Some(r) => Err(format!("No exchange rates for today: the last are of {}", r.date)),
        None => Err(trouble),
    }
}
fn get(address: &str) -> Result<Vec<u8>, String> {
    use objc2_foundation::*;
    let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    config.setTimeoutIntervalForRequest(10.0);
    config.setTimeoutIntervalForResource(20.0);
    config.setRequestCachePolicy(NSURLRequestCachePolicy::ReloadIgnoringLocalCacheData);
    let session = NSURLSession::sessionWithConfiguration(&config);
    let url = NSURL::URLWithString(&NSString::from_str(address)).ok_or("This is no address")?;
    let (tell, answer) = std::sync::mpsc::channel();
    let done = block2::RcBlock::new(move |data: *mut NSData, reply: *mut NSURLResponse, error: *mut NSError| {
        // SAFETY: the system gives valid objects or null
        let r = match unsafe { (data.as_ref(), reply.as_ref(), error.as_ref()) } {
            (_, _, Some(e)) if [-1009, -1020].contains(&e.code()) => Err("No internet: exchange rates need a connection".to_string()),
            (_, _, Some(e)) => Err(format!("Exchange rates are out of reach: {}", e.localizedDescription())),
            (Some(d), Some(r), None) => match r.downcast_ref::<NSHTTPURLResponse>().map_or(200, |r| r.statusCode()) {
                200 => Ok(d.to_vec()),
                n => Err(format!("The source of exchange rates answers with error {n}")),
            },
            _ => Err("The source of exchange rates gives no answer".into()),
        };
        let _ = tell.send(r);
    });
    // SAFETY: the block has the signature of a completion handler and may run on any thread
    let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &done) };
    task.resume();
    let r = answer.recv_timeout(Duration::from_secs(25)).unwrap_or(Err("The source of exchange rates gives no answer".into()));
    session.finishTasksAndInvalidate();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Sheet;

    fn run(text: &str, rates: Known) -> Vec<String> {
        let s = Sheet { digits: 12, rates, ..Default::default() };
        s.run(text).0.iter().map(crate::line).collect()
    }
    fn some() -> Known {
        Some(Ok(Rc::new(Rates::read(br#"{"date":"2026-12-30","eur":{"eur":1,"usd":1.06274257,"rub":87.143648,"jpy":172.7}}"#).unwrap())))
    }
    const NOTE: &str = "  (rates of 2026-12-30, currency-api)";

    #[test]
    fn conversion() {
        for (text, want) in [
            ("100 EUR -> RUR", "8714.36 RUR"), ("100 € -> ₽", "8714.36 RUB"), ("100 eur -> rub", "8714.36 rub"), ("1 EUR -> USD", "1.06274 USD"), ("1 RUB -> EUR", "0.0114753 EUR"),
            ("1000000 EUR -> RUB", "87143648 RUB"), ("100 EUR + 100 USD", "194.1 EUR"), ("20 EUR/h * 8 h -> USD", "170.04 USD"), ("EUR -> USD", "1.06274 USD"), ("100 $ -> EUR", "94.1 EUR"), ("100$ + 1 EUR", "101.06 USD"),
        ] {
            assert_eq!(run(text, some()), [format!("{want}{NOTE}")], "{text}");
        }
        assert_eq!(run("1 EUR\nw = 20 USD/h\nw * 8 h", some())[1..], ["20 USD/h", "160 USD"]);
        assert_eq!(run("a = 100 EUR\nb = a -> RUB\nb * 2", some())[2], format!("17428.73 RUB{NOTE}"));
        assert_eq!(run("100 EUR -> kg", some()), ["! Cannot convert between EUR and g"]);
        assert_eq!(run("3 GEL -> EUR", some()), ["! The source has no rate for this currency"]);
    }
    #[test]
    fn without_rates() {
        // One currency needs no rate, and stands in its own name.
        assert_eq!(run("w = 20 USD/h\nw * 8 h\n1/3 * 1 USD", None)[1..], ["160 USD", "0.333333333333 USD"]);
        assert!(!used());
        assert_eq!(run("a = 100 EUR -> RUR\na * 2\n2 + 2", None), ["…", "…", "4"]);
        assert!(used());
        assert_eq!(run("100 EUR -> RUR\n5 EUR", Some(Err("No internet".into()))), ["! No internet", "5 EUR"]);
    }
    #[test]
    fn names_and_days() {
        for c in all() { assert_eq!(code(c), Some(c)); assert!(crate::units::other(c), "{c} is another unit") }
        assert_eq!((day("1970-01-01"), day("2000-03-01"), day("2026-12-30"), day("soon")), (Some(0), Some(11017), Some(20817), None));
        assert!(Rates::read(b"<html>").is_none());
    }
    /// The real source: cargo test real_rates -- --ignored
    #[test]
    #[ignore]
    fn real_rates() {
        let r = fetch().unwrap();
        println!("{} RUB {}", r.date, r.per_euro["RUB"]);
        let missing: Vec<_> = all().filter(|c| !r.per_euro.contains_key(*c)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
