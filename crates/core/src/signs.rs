//! Signs that are written as something else: by name in a page, by a number of Windows, or as a letter in a typeface of pictures.
use std::collections::HashMap;
use std::sync::LazyLock;

/// The names of HTML, and where the sign is in Unicode.
const NAMES: &str = "\
     Tab=9 NewLine=a excl=21 QUOT=22 quot=22 num=23 dollar=24 percnt=25 AMP=26 amp=26 apos=27 lpar=28 rpar=29 ast=2a plus=2b comma=2c period=2e sol=2f colon=3a semi=3b LT=3c lt=3c equals=3d \
     GT=3e gt=3e quest=3f commat=40 lbrack=5b lsqb=5b bsol=5c rbrack=5d rsqb=5d Hat=5e UnderBar=5f lowbar=5f grave=60 lbrace=7b lcub=7b VerticalLine=7c verbar=7c vert=7c rbrace=7d rcub=7d \
     NonBreakingSpace=a0 nbsp=a0 iexcl=a1 cent=a2 pound=a3 curren=a4 yen=a5 brvbar=a6 sect=a7 uml=a8 COPY=a9 copy=a9 ordf=aa laquo=ab not=ac shy=ad REG=ae reg=ae macr=af deg=b0 plusmn=b1 \
     pm=b1 sup2=b2 sup3=b3 acute=b4 micro=b5 para=b6 CenterDot=b7 centerdot=b7 middot=b7 cedil=b8 sup1=b9 ordm=ba raquo=bb frac14=bc frac12=bd half=bd frac34=be iquest=bf Agrave=c0 Aacute=c1 \
     Acirc=c2 Atilde=c3 Auml=c4 Aring=c5 angst=c5 AElig=c6 Ccedil=c7 Egrave=c8 Eacute=c9 Ecirc=ca Euml=cb Igrave=cc Iacute=cd Icirc=ce Iuml=cf ETH=d0 Ntilde=d1 Ograve=d2 Oacute=d3 Ocirc=d4 \
     Otilde=d5 Ouml=d6 times=d7 Oslash=d8 Ugrave=d9 Uacute=da Ucirc=db Uuml=dc Yacute=dd THORN=de szlig=df agrave=e0 aacute=e1 acirc=e2 atilde=e3 auml=e4 aring=e5 aelig=e6 ccedil=e7 \
     egrave=e8 eacute=e9 ecirc=ea euml=eb igrave=ec iacute=ed icirc=ee iuml=ef eth=f0 ntilde=f1 ograve=f2 oacute=f3 ocirc=f4 otilde=f5 ouml=f6 div=f7 divide=f7 oslash=f8 ugrave=f9 uacute=fa \
     ucirc=fb uuml=fc yacute=fd thorn=fe yuml=ff Amacr=100 amacr=101 Abreve=102 abreve=103 Aogon=104 aogon=105 Cacute=106 cacute=107 Ccirc=108 ccirc=109 Cdot=10a cdot=10b Ccaron=10c \
     ccaron=10d Dcaron=10e dcaron=10f Dstrok=110 dstrok=111 Emacr=112 emacr=113 Edot=116 edot=117 Eogon=118 eogon=119 Ecaron=11a ecaron=11b Gcirc=11c gcirc=11d Gbreve=11e gbreve=11f Gdot=120 \
     gdot=121 Gcedil=122 Hcirc=124 hcirc=125 Hstrok=126 hstrok=127 Itilde=128 itilde=129 Imacr=12a imacr=12b Iogon=12e iogon=12f Idot=130 imath=131 inodot=131 IJlig=132 ijlig=133 Jcirc=134 \
     jcirc=135 Kcedil=136 kcedil=137 kgreen=138 Lacute=139 lacute=13a Lcedil=13b lcedil=13c Lcaron=13d lcaron=13e Lmidot=13f lmidot=140 Lstrok=141 lstrok=142 Nacute=143 nacute=144 Ncedil=145 \
     ncedil=146 Ncaron=147 ncaron=148 napos=149 ENG=14a eng=14b Omacr=14c omacr=14d Odblac=150 odblac=151 OElig=152 oelig=153 Racute=154 racute=155 Rcedil=156 rcedil=157 Rcaron=158 \
     rcaron=159 Sacute=15a sacute=15b Scirc=15c scirc=15d Scedil=15e scedil=15f Scaron=160 scaron=161 Tcedil=162 tcedil=163 Tcaron=164 tcaron=165 Tstrok=166 tstrok=167 Utilde=168 utilde=169 \
     Umacr=16a umacr=16b Ubreve=16c ubreve=16d Uring=16e uring=16f Udblac=170 udblac=171 Uogon=172 uogon=173 Wcirc=174 wcirc=175 Ycirc=176 ycirc=177 Yuml=178 Zacute=179 zacute=17a Zdot=17b \
     zdot=17c Zcaron=17d zcaron=17e fnof=192 circ=2c6 caron=2c7 breve=2d8 dot=2d9 ring=2da ogon=2db tilde=2dc dblac=2dd Alpha=391 Beta=392 Gamma=393 Delta=394 Epsilon=395 Zeta=396 Eta=397 \
     Theta=398 Iota=399 Kappa=39a Lambda=39b Mu=39c Nu=39d Xi=39e Omicron=39f Pi=3a0 Rho=3a1 Sigma=3a3 Tau=3a4 Upsilon=3a5 Phi=3a6 Chi=3a7 Psi=3a8 Omega=3a9 ohm=3a9 alpha=3b1 beta=3b2 \
     gamma=3b3 delta=3b4 epsi=3b5 epsilon=3b5 zeta=3b6 eta=3b7 theta=3b8 iota=3b9 kappa=3ba lambda=3bb mu=3bc nu=3bd xi=3be omicron=3bf pi=3c0 rho=3c1 sigmaf=3c2 sigmav=3c2 varsigma=3c2 \
     sigma=3c3 tau=3c4 upsi=3c5 upsilon=3c5 phi=3c6 chi=3c7 psi=3c8 omega=3c9 thetasym=3d1 thetav=3d1 vartheta=3d1 Upsi=3d2 upsih=3d2 straightphi=3d5 varphi=3d5 piv=3d6 straightepsilon=3f5 \
     varepsilon=3f5 ensp=2002 emsp=2003 emsp13=2004 emsp14=2005 numsp=2007 puncsp=2008 ThinSpace=2009 thinsp=2009 hairsp=200a ZeroWidthSpace=200b zwnj=200c zwj=200d lrm=200e rlm=200f \
     dash=2010 hyphen=2010 ndash=2013 mdash=2014 horbar=2015 lsquo=2018 rsquo=2019 rsquor=2019 lsquor=201a sbquo=201a ldquo=201c rdquo=201d rdquor=201d bdquo=201e ldquor=201e dagger=2020 \
     Dagger=2021 bull=2022 bullet=2022 nldr=2025 hellip=2026 mldr=2026 permil=2030 prime=2032 Prime=2033 lsaquo=2039 rsaquo=203a oline=203e frasl=2044 MediumSpace=205f NoBreak=2060 euro=20ac \
     image=2111 numero=2116 copysr=2117 weierp=2118 real=211c TRADE=2122 trade=2122 mho=2127 alefsym=2135 frac13=2153 frac23=2154 frac15=2155 frac25=2156 frac35=2157 frac45=2158 frac16=2159 \
     frac56=215a frac18=215b frac38=215c frac58=215d frac78=215e LeftArrow=2190 larr=2190 leftarrow=2190 UpArrow=2191 uarr=2191 uparrow=2191 RightArrow=2192 rarr=2192 rightarrow=2192 \
     DownArrow=2193 darr=2193 downarrow=2193 LeftRightArrow=2194 harr=2194 leftrightarrow=2194 updownarrow=2195 varr=2195 nwarr=2196 nearr=2197 searr=2198 swarr=2199 rarrw=219d crarr=21b5 \
     Leftarrow=21d0 lArr=21d0 uArr=21d1 Rightarrow=21d2 rArr=21d2 dArr=21d3 hArr=21d4 iff=21d4 forall=2200 part=2202 exist=2203 nexist=2204 empty=2205 emptyset=2205 varnothing=2205 \
     nabla=2207 isin=2208 notin=2209 ni=220b prod=220f sum=2211 minus=2212 mnplus=2213 mp=2213 setminus=2216 lowast=2217 compfn=2218 radic=221a prop=221d infin=221e ang=2220 and=2227 or=2228 \
     cap=2229 cup=222a int=222b there4=2234 therefore=2234 becaus=2235 because=2235 sim=223c cong=2245 approx=2248 asymp=2248 ne=2260 equiv=2261 le=2264 leq=2264 ge=2265 geq=2265 sub=2282 \
     sup=2283 nsub=2284 sube=2286 supe=2287 oplus=2295 otimes=2297 perp=22a5 sdot=22c5 Cap=22d2 Cup=22d3 vellip=22ee ctdot=22ef lceil=2308 rceil=2309 lfloor=230a rfloor=230b lang=2329 \
     rang=232a boxh=2500 boxv=2502 block=2588 blk12=2592 squ=25a1 square=25a1 blacksquare=25aa squf=25aa utrif=25b4 utri=25b5 rtrif=25b8 rtri=25b9 dtrif=25be dtri=25bf ltrif=25c2 ltri=25c3 \
     loz=25ca cir=25cb bigstar=2605 starf=2605 star=2606 phone=260e female=2640 male=2642 spades=2660 spadesuit=2660 clubs=2663 clubsuit=2663 hearts=2665 heartsuit=2665 diams=2666 sung=266a \
     flat=266d natural=266e sharp=266f check=2713 checkmark=2713 cross=2717 Longrightarrow=27f9 infintie=29dd";

/// The letters of Windows from 128 to 159.
const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

/// Letters of typefaces, and the sign that shows the same.
const SYMBOL: &str = "\
     21! 22∀ 23# 24∃ 25% 26& 27∋ 28( 29) 2a∗ 2b+ 2c, 2d− 2e. 2f/ 300 311 322 333 344 355 366 377 388 399 3a: 3b; 3c< 3d= 3e> 3f? 40≅ 41Α 42Β 43Χ 44Δ 45Ε 46Φ 47Γ 48Η 49Ι 4aϑ 4bΚ 4cΛ 4dΜ 4eΝ \
     4fΟ 50Π 51Θ 52Ρ 53Σ 54Τ 55Υ 56ς 57Ω 58Ξ 59Ψ 5aΖ 5b[ 5c∴ 5d] 5e⊥ 5f_ 61α 62β 63χ 64δ 65ε 66φ 67γ 68η 69ι 6aϕ 6bκ 6cλ 6dμ 6eν 6fο 70π 71θ 72ρ 73σ 74τ 75υ 76ϖ 77ω 78ξ 79ψ 7aζ 7b{ 7c| 7d} \
     7e∼ a1ϒ a2′ a3≤ a4⁄ a5∞ a6ƒ a7♣ a8♦ a9♥ aa♠ ab↔ ac← ad↑ ae→ af↓ b0° b1± b2″ b3≥ b4× b5∝ b6∂ b7• b8÷ b9≠ ba≡ bb≈ bc… bf↵ c0ℵ c1ℑ c2ℜ c3℘ c4⊗ c5⊕ c6∅ c7∩ c8∪ c9⊃ ca⊇ cb⊄ cc⊂ cd⊆ ce∈ cf∉ \
     d0∠ d1∇ d2® d3© d4™ d5∏ d6√ d7⋅ d8¬ d9∧ da∨ db⇔ dc⇐ dd⇑ de⇒ df⇓ e0◊ e1⟨ e2® e3© e4™ e5∑ f1⟩ f2∫";

const WINGDINGS: &str = "\
     21✏ 22✂ 23✁ 25🔔 26📖 28☎ 29✆ 2a✉ 30📁 31📂 36⌛ 37⌨ 3c💾 3e✇ 3f✍ 41✌ 43👍 44👎 45☜ 46☞ 47☝ 48☟ 49✋ 4a☺ 4b😐 4c☹ 4d💣 4e☠ 4f⚐ 51✈ 52☼ 53💧 54❄ 55✝ 56✞ 58✠ 59✡ 5a☪ 5b☯ 5cॐ 5d☸ 5e♈ 5f♉ 60♊ 61♋ 62♌ \
     63♍ 64♎ 65♏ 66♐ 67♑ 68♒ 69♓ 6c● 6d❍ 6e■ 6f□ 71❑ 72❒ 75◆ 76❖ 7a⌘ 80⓪ 81① 82② 83③ 84④ 85⑤ 86⑥ 87⑦ 88⑧ 89⑨ 8a⑩ 8b⓿ 8c❶ 8d❷ 8e❸ 8f❹ 90❺ 91❻ 92❼ 93❽ 94❾ 95❿ 9e· 9f• a1○ a4◉ a7▪ a8◻ ab★ b5✪ \
     b6✰ b7🕐 b8🕑 b9🕒 ba🕓 bb🕔 bc🕕 bd🕖 be🕗 bf🕘 c0🕙 c1🕚 c2🕛 d5⌫ d6⌦ d8➢ df← e0→ e1↑ e2↓ e3↖ e4↗ e5↙ e6↘ e7⬅ e8➔ e9⬆ ea⬇ ef⇦ f0⇨ f1⇧ f2⇩ f3⬄ f4⇳ fb✗ fc✔ fd☒ fe☑";

const WINGDINGS_2: &str = "\
     4f✗ 50✓ 51☒ 52☑ 53☒ 54☒ 69⓪ 6a① 6b② 6c③ 6d④ 6e⑤ 6f⑥ 70⑦ 71⑧ 72⑨ 73⑩ 74⓿ 75❶ 76❷ 77❸ 78❹ 79❺ 7a❻ 7b❼ 7c❽ 7d❾ 7e❿ 96• 97● 98● 99○ a1■ a2■ a3□ ae◆ af◇";

const WINGDINGS_3: &str = "\
     21← 22→ 23↑ 24↓ 25↖ 26↗ 27↙ 28↘ 31↔ 32↕ 66← 67→ 68↑ 69↓ 6a↖ 6b↗ 6c↙ 6d↘ 70▲ 71▼ 72△ 73▽ 74◀ 75▶ 76◁ 77▷ 78◣ 79◢ 7a◤ 7b◥ 7c◂ 7d▸ 7e▴ 80▾";

const WEBDINGS: &str = "\
     25🏆 2c🌶 33◀ 34▶ 35▲ 36▼ 37⏪ 38⏩ 39⏮ 3a⏭ 3b⏸ 3c⏹ 3d⏺ 40🛠 48🏠 4c🔍 4e👁 4f👂 59♥ 61✔ 62🚲 63□ 64🛡 65📦 67■ 68🚑 69ℹ 6a✈ 6e● 72✖ 73❓ 75🚇 76🚍 77⛳ 78🚫 79⛔ 7a🚭 7e⚡ 80🚹 81🚺 fc🌍 fd🌏 fe🌎";

fn pairs(list: &'static str) -> HashMap<u32, char> {
    list.split(' ').filter_map(|p| Some((u32::from_str_radix(p.get(..2)?, 16).ok()?, p[2..].chars().next()?))).collect()
}
/// `&uuml;`, without the two signs around it.
pub fn named(name: &str) -> Option<char> {
    static ALL: LazyLock<HashMap<&str, char>> =
        LazyLock::new(|| NAMES.split(' ').filter_map(|p| p.split_once('=').and_then(|(n, c)| Some((n, char::from_u32(u32::from_str_radix(c, 16).ok()?)?)))).collect());
    ALL.get(name).copied()
}
/// `&#252;`. Programs of old mean the letters of Windows where there are none in Unicode, and every browser knows that.
pub fn numbered(n: u32) -> Option<char> {
    match n {
        128..=159 => WINDOWS.chars().nth(n as usize - 128),
        _ => char::from_u32(n),
    }
}

/// A typeface with pictures in the place of letters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face(usize);
const FACES: [(&[&str], &str); 5] =
    [(&["symbol", "symbolmt"], SYMBOL), (&["wingdings"], WINGDINGS), (&["wingdings 2", "wingdings2"], WINGDINGS_2), (&["wingdings 3", "wingdings3"], WINGDINGS_3), (&["webdings"], WEBDINGS)];
/// What a letter is in such a typeface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// The same picture as a sign of its own.
    Is(char),
    /// There is none like it: it needs its typeface.
    Only,
    /// It is no letter of the typeface, but an ordinary sign.
    Other,
}
impl Face {
    /// The first name in a list of typefaces counts.
    pub fn of(family: &str) -> Option<Face> {
        let name = family.split(',').next()?.trim().trim_matches(['"', '\'']).trim().to_lowercase();
        FACES.iter().position(|f| f.0.contains(&name.as_str())).map(Face)
    }
    /// Which letter of the typeface is meant.
    pub fn code(c: char) -> Option<u32> {
        match c as u32 {
            n @ (0x21..=0x7e | 0xa1..=0xff) => Some(n),
            n @ 0xf021..=0xf0ff => Some(n - 0xf000),
            _ => WINDOWS.chars().position(|w| w == c).map(|n| n as u32 + 128),
        }
    }
    pub fn sign(self, c: char) -> Sign {
        static ALL: LazyLock<[HashMap<u32, char>; 5]> = LazyLock::new(|| FACES.map(|f| pairs(f.1)));
        match Face::code(c) {
            Some(n) => match ALL[self.0].get(&n) {
                Some(c) => Sign::Is(*c),
                None if (c as u32) < 0x100 || n + 0xf000 == c as u32 => Sign::Only,
                None => Sign::Other,
            },
            None => Sign::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_have_names_and_numbers() {
        for (n, c) in [
            ("uuml", 'ü'),
            ("Eacute", 'É'),
            ("szlig", 'ß'),
            ("iquest", '¿'),
            ("euro", '€'),
            ("nbsp", '\u{a0}'),
            ("zwnj", '\u{200c}'),
            ("rArr", '⇒'),
            ("apos", '\''),
            ("quot", '"'),
            ("Zcaron", 'Ž'),
            ("NewLine", '\n'),
        ] {
            assert_eq!(named(n), Some(c), "{n}");
        }
        assert_eq!((named("nope"), named(""), named("Uuml "), NAMES.split(' ').filter(|p| !p.contains('=')).count()), (None, None, None, 0));
        assert!(NAMES.split(' ').count() > 500 && NAMES.split(' ').all(|p| named(p.split('=').next().unwrap()).is_some()));
        assert_eq!([145, 146, 147, 150, 128, 159, 160, 252].map(numbered), ['‘', '’', '“', '–', '€', 'Ÿ', '\u{a0}', 'ü'].map(Some));
        assert_eq!((numbered(0xd800), numbered(0x11_0000), WINDOWS.chars().count()), (None, None, 32));
    }
    #[test]
    fn letters_of_picture_typefaces_are_signs() {
        let of = |f: &str, c: char| Face::of(f).unwrap().sign(c);
        for (f, c, is) in [
            ("Symbol", '\u{b7}', '•'),
            ("Symbol", 'a', 'α'),
            ("Symbol", '\u{f0b7}', '•'),
            ("Wingdings", 'J', '☺'),
            ("\"Wingdings\", serif", '(', '☎'),
            ("Wingdings", '§', '▪'),
            ("Wingdings", 'ü', '✔'),
            ("wingdings", '\u{f0e0}', '→'),
            ("Wingdings 2", 'P', '✓'),
            ("'Wingdings 3'", 'u', '▶'),
            ("Webdings", 'a', '✔'),
        ] {
            assert_eq!(of(f, c), Sign::Is(is), "{f} {c}");
        }
        assert_eq!((of("Wingdings", '$'), of("Wingdings", ' '), of("Wingdings", '☺'), of("Symbol", '\u{a0}')), (Sign::Only, Sign::Other, Sign::Other, Sign::Other));
        assert_eq!(Face::of("Arial, Symbol"), None);
        // Nothing is said twice, and no line of a list ran into the next.
        for f in FACES {
            assert!(f.1.split(' ').all(|p| p.chars().count() == 3 && p.get(..2).is_some_and(|h| u32::from_str_radix(h, 16).is_ok())), "{}", f.0[0]);
            assert_eq!(pairs(f.1).len(), f.1.split(' ').count(), "{}", f.0[0]);
        }
    }
}
