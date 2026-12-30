//! Cities and the names Windows has for their time zones.
use crate::search::folded;
use serde::{Deserialize, Serialize};

/// Clocks for other cities, and days to count down to, of each.
pub const MOST: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct City {
    pub name: String,
    /// The key of its time zone.
    pub zone: String,
}
/// Name, country, time zone (nearly all of them end in "Standard Time").
const ALL: &str = "\
Abu Dhabi|United Arab Emirates|Arabian\n\
Accra|Ghana|Greenwich\n\
Addis Ababa|Ethiopia|E. Africa\n\
Adelaide|Australia|Cen. Australia\n\
Algiers|Algeria|W. Central Africa\n\
Almaty|Kazakhstan|Qyzylorda\n\
Amman|Jordan|Jordan\n\
Amsterdam|Netherlands|W. Europe\n\
Anchorage|United States|Alaskan\n\
Ankara|Turkey|Turkey\n\
Astana|Kazakhstan|Qyzylorda\n\
Athens|Greece|GTB\n\
Atlanta|United States|Eastern\n\
Auckland|New Zealand|New Zealand\n\
Baghdad|Iraq|Arabic\n\
Baku|Azerbaijan|Azerbaijan\n\
Bangkok|Thailand|SE Asia\n\
Barcelona|Spain|Romance\n\
Beijing|China|China\n\
Beirut|Lebanon|Middle East\n\
Belgrade|Serbia|Central Europe\n\
Berlin|Germany|W. Europe\n\
Bogotá|Colombia|SA Pacific\n\
Boston|United States|Eastern\n\
Brasília|Brazil|E. South America\n\
Bratislava|Slovakia|Central Europe\n\
Brisbane|Australia|E. Australia\n\
Brussels|Belgium|Romance\n\
Bucharest|Romania|GTB\n\
Budapest|Hungary|Central Europe\n\
Buenos Aires|Argentina|Argentina\n\
Cairo|Egypt|Egypt\n\
Calgary|Canada|Mountain\n\
Cape Town|South Africa|South Africa\n\
Caracas|Venezuela|Venezuela\n\
Casablanca|Morocco|Morocco\n\
Chennai|India|India\n\
Chicago|United States|Central\n\
Colombo|Sri Lanka|Sri Lanka\n\
Copenhagen|Denmark|Romance\n\
Dakar|Senegal|Greenwich\n\
Dallas|United States|Central\n\
Damascus|Syria|Syria\n\
Delhi|India|India\n\
Denver|United States|Mountain\n\
Detroit|United States|Eastern\n\
Dhaka|Bangladesh|Bangladesh\n\
Doha|Qatar|Arab\n\
Dubai|United Arab Emirates|Arabian\n\
Dublin|Ireland|GMT\n\
Edinburgh|United Kingdom|GMT\n\
Frankfurt|Germany|W. Europe\n\
Geneva|Switzerland|W. Europe\n\
Guatemala City|Guatemala|Central America\n\
Halifax|Canada|Atlantic\n\
Hanoi|Vietnam|SE Asia\n\
Havana|Cuba|Cuba\n\
Helsinki|Finland|FLE\n\
Ho Chi Minh City|Vietnam|SE Asia\n\
Hong Kong|China|China\n\
Honolulu|United States|Hawaiian\n\
Houston|United States|Central\n\
Islamabad|Pakistan|Pakistan\n\
Istanbul|Turkey|Turkey\n\
Jakarta|Indonesia|SE Asia\n\
Jeddah|Saudi Arabia|Arab\n\
Jerusalem|Jerusalem|Israel\n\
Johannesburg|South Africa|South Africa\n\
Kabul|Afghanistan|Afghanistan\n\
Karachi|Pakistan|Pakistan\n\
Kathmandu|Nepal|Nepal\n\
Khartoum|Sudan|Sudan\n\
Kolkata|India|India\n\
Kuala Lumpur|Malaysia|Singapore\n\
Kuwait City|Kuwait|Arab\n\
Kyiv|Ukraine|FLE\n\
Lagos|Nigeria|W. Central Africa\n\
Lahore|Pakistan|Pakistan\n\
Las Vegas|United States|Pacific\n\
Lima|Peru|SA Pacific\n\
Lisbon|Portugal|GMT\n\
London|United Kingdom|GMT\n\
Los Angeles|United States|Pacific\n\
Lyon|France|Romance\n\
Madrid|Spain|Romance\n\
Manama|Bahrain|Arab\n\
Manchester|United Kingdom|GMT\n\
Manila|Philippines|Singapore\n\
Mecca|Saudi Arabia|Arab\n\
Medina|Saudi Arabia|Arab\n\
Melbourne|Australia|AUS Eastern\n\
Mexico City|Mexico|Central Standard Time (Mexico)\n\
Miami|United States|Eastern\n\
Milan|Italy|W. Europe\n\
Minsk|Belarus|Belarus\n\
Montevideo|Uruguay|Montevideo\n\
Montreal|Canada|Eastern\n\
Moscow|Russia|Russian\n\
Mumbai|India|India\n\
Munich|Germany|W. Europe\n\
Muscat|Oman|Arabian\n\
Nairobi|Kenya|E. Africa\n\
New York|United States|Eastern\n\
Osaka|Japan|Tokyo\n\
Oslo|Norway|W. Europe\n\
Ottawa|Canada|Eastern\n\
Panama City|Panama|SA Pacific\n\
Paris|France|Romance\n\
Perth|Australia|W. Australia\n\
Philadelphia|United States|Eastern\n\
Phoenix|United States|US Mountain\n\
Prague|Czechia|Central Europe\n\
Quito|Ecuador|SA Pacific\n\
Ramallah|Palestine|West Bank\n\
Reykjavík|Iceland|Greenwich\n\
Riga|Latvia|FLE\n\
Rio de Janeiro|Brazil|E. South America\n\
Riyadh|Saudi Arabia|Arab\n\
Rome|Italy|W. Europe\n\
San Francisco|United States|Pacific\n\
San Juan|Puerto Rico|SA Western\n\
Sana'a|Yemen|Arab\n\
Santiago|Chile|Pacific SA\n\
Santo Domingo|Dominican Republic|SA Western\n\
São Paulo|Brazil|E. South America\n\
Sarajevo|Bosnia and Herzegovina|Central European\n\
Seattle|United States|Pacific\n\
Seoul|South Korea|Korea\n\
Shanghai|China|China\n\
Singapore|Singapore|Singapore\n\
Sofia|Bulgaria|FLE\n\
St. John's|Canada|Newfoundland\n\
Stockholm|Sweden|W. Europe\n\
Sydney|Australia|AUS Eastern\n\
Taipei|Taiwan|Taipei\n\
Tallinn|Estonia|FLE\n\
Tashkent|Uzbekistan|West Asia\n\
Tbilisi|Georgia|Georgian\n\
Tehran|Iran|Iran\n\
Tokyo|Japan|Tokyo\n\
Toronto|Canada|Eastern\n\
Tripoli|Libya|Libya\n\
Tunis|Tunisia|W. Central Africa\n\
Ulaanbaatar|Mongolia|Ulaanbaatar\n\
Vancouver|Canada|Pacific\n\
Vienna|Austria|W. Europe\n\
Vilnius|Lithuania|FLE\n\
Warsaw|Poland|Central European\n\
Washington|United States|Eastern\n\
Wellington|New Zealand|New Zealand\n\
Yangon|Myanmar|Myanmar\n\
Yerevan|Armenia|Caucasus\n\
Zagreb|Croatia|Central European\n\
Zurich|Switzerland|W. Europe";

fn all() -> impl Iterator<Item = [&'static str; 3]> {
    ALL.lines().filter_map(|l| {
        let mut p = l.split('|');
        Some([p.next()?, p.next()?, p.next()?])
    })
}
fn zone(z: &str) -> String {
    if z.contains("Time") {
        z.into()
    } else {
        format!("{z} Standard Time")
    }
}
/// Those whose name begins like that, then those with such a word in it, then those in such a country.
pub fn find(text: &str) -> Vec<(City, &'static str)> {
    /// Short, former and other names.
    const ALSO: [(&str, &str); 14] = [
        ("nyc", "New York"),
        ("la", "Los Angeles"),
        ("sf", "San Francisco"),
        ("dc", "Washington"),
        ("uk", "United Kingdom"),
        ("england", "United Kingdom"),
        ("usa", "United States"),
        ("us", "United States"),
        ("uae", "United Arab Emirates"),
        ("kiev", "Kyiv"),
        ("bombay", "Mumbai"),
        ("peking", "Beijing"),
        ("saigon", "Ho Chi Minh City"),
        ("constantinople", "Istanbul"),
    ];
    let q = folded(text.trim());
    let also = ALSO.iter().find(|a| a.0 == q).map(|a| find(a.1)).unwrap_or_default();
    if q.is_empty() {
        return vec![];
    }
    let word = |s: &str| folded(s).split(' ').any(|w| w.starts_with(&q));
    let mut found: Vec<_> = all()
        .filter_map(|c| {
            let rank = match () {
                _ if folded(c[0]).starts_with(&q) => 0,
                _ if word(c[0]) => 1,
                _ if folded(c[1]).starts_with(&q) || word(c[1]) => 2,
                _ => return None,
            };
            Some((rank, c))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    let mut out = also;
    for (_, [name, country, z]) in found {
        let c = (City { name: name.into(), zone: zone(z) }, country);
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}
/// Every zone in the list.
pub fn zones() -> Vec<String> {
    let mut v: Vec<String> = all().map(|c| zone(c[2])).collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_city_is_found_by_its_name_and_its_country() {
        let first = |q: &str| find(q).first().map(|c| (c.0.name.clone(), c.0.zone.clone()));
        assert_eq!(first("tok"), Some(("Tokyo".into(), "Tokyo Standard Time".into())));
        assert_eq!(first("SAO"), Some(("São Paulo".into(), "E. South America Standard Time".into())));
        assert_eq!(first("york").unwrap().0, "New York");
        assert_eq!(first("mexico").unwrap().1, "Central Standard Time (Mexico)");
        assert!(find("japan").len() >= 2 && find("").is_empty() && find("Atlantis").is_empty());
        assert!(all().count() > 140 && ALL.lines().count() == all().count());
    }
    #[test]
    fn other_names_are_known_too() {
        let first = |q: &str| find(q).first().map(|f| f.0.name.clone()).unwrap_or_default();
        for (q, is) in [("NYC", "New York"), ("Kiev", "Kyiv"), ("bombay", "Mumbai"), ("Saigon", "Ho Chi Minh City"), ("LA", "Los Angeles")] {
            assert_eq!(first(q), is, "{q}");
        }
        assert!(find("uk")[0].1 == "United Kingdom" && find("uk").iter().any(|f| f.0.name == "Kyiv") && find("UAE")[0].1 == "United Arab Emirates");
    }
}
