//! Surus sirasinda yonlendirme: rotadaki yer, sapma, sesli uyarilarin zamani.
use crate::route::{Kind, Pt, Route};

pub struct Nav {
    pub route: Route, pub at: f64, pub snapped: Option<(Pt, f64)>, pub arrived: bool,
    /// Son konumdan bu yana gecen sure (sn); bazi alicilar saniyede 5 konum yollar
    pub dt: f64,
    off: f64, spoken: (usize, u8), cam: usize, toll: bool, over: bool, pub voice: Vec<String>,
}

/// Kaydi olan uzakliklardan en yakini
fn distance_clip(m: f64) -> String {
    const D: [u32; 24] = [50, 100, 150, 200, 250, 300, 400, 500, 600, 700, 800, 900, 1000, 1500, 2000, 3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000, 15000];
    format!("d_{}", D.iter().min_by(|a, b| (**a as f64 - m).abs().total_cmp(&(**b as f64 - m).abs())).unwrap())
}

impl Nav {
    pub fn new(route: Route, again: bool) -> Nav {
        let mut n = Nav { route, at: 0.0, snapped: None, arrived: false, dt: 1.0, off: 0.0, spoken: (usize::MAX, 0), cam: 0, toll: false, over: false, voice: vec![] };
        if !again { n.voice.push("x_basla".into()); }
        n
    }
    pub fn next(&self) -> usize { self.route.steps.iter().position(|s| s.at > self.at + 4.0).unwrap_or(self.route.steps.len() - 1) }

    /// true: rotadan cikildi, yeniden hesapla. speed m/s, heading derece (yoksa negatif)
    pub fn update(&mut self, p: Pt, speed: f64, heading: f64, accuracy: f64) -> bool {
        if self.arrived { return false; }
        // Hedefin dibinde (otopark, site ici) cizgiden sapsa da varilmis sayilir; yeniden rota aranmaz.
        let end = *self.route.pts.last().unwrap();
        if self.route.pts.len() < 2 || self.route.meters - self.at < 300.0 && crate::data::distance(p, end) < 25.0 {
            self.at = self.route.meters;
            self.arrive();
            return false;
        }
        // Once yakin cevre, bulunamazsa ileride daha genis alan (tunel cikisi gibi).
        let limit = 20.0 + accuracy.min(35.0) * 0.8;
        // Yonu tutuyorsa cizgiden biraz uzak olmak sapma degildir (ucuz alici, genis yol).
        let along = |b: f64| speed > 4.0 && heading >= 0.0 && ((heading - b + 540.0).rem_euclid(360.0) - 180.0).abs() < 25.0;
        // Yol kendi ustunden gecebilir (kavsak halkasi): beklenen yerin yakini uyuyorsa ileriye atlanmaz.
        let near = if heading >= 0.0 && speed > 2.0 { self.route.locate_along(p, self.at, 40.0 + speed * 3.0, heading).filter(|h| h.1 < limit * 0.7) } else { None };
        let hit = near.or_else(|| self.route.locate(p, self.at, 120.0 + speed * 6.0)).filter(|h| h.1 < limit * if along(h.3) { 1.5 } else { 1.0 }).or_else(|| self.route.locate(p, self.at, 4000.0).filter(|h| h.1 < limit * 0.7));
        let wrong_way = |b: f64| speed > 4.0 && heading >= 0.0 && ((heading - b + 540.0).rem_euclid(360.0) - 180.0).abs() > 110.0;
        // Baska yola sapildi: hem uzaklasiyor hem yonu tutmuyor. Mesafe sinirini beklemeden anlasilir.
        let leaving = |off: f64, b: f64| off > 10.0 + accuracy.min(20.0) * 0.8 && speed > 3.0 && heading >= 0.0 && ((heading - b + 540.0).rem_euclid(360.0) - 180.0).abs() > 40.0;
        // En yakin parca ters yondeyse, yani basinda gidis yonune uyan parca var mi?
        let hit = match hit {
            Some((_, off, _, b)) if wrong_way(b) || leaving(off, b) => self.route.locate_along(p, self.at, 120.0 + speed * 6.0, heading).filter(|h| h.1 < limit && !leaving(h.1, h.3)).or(hit),
            h => h,
        };
        match hit {
            Some((at, off, q, b)) if !wrong_way(b) && !leaving(off, b) => { self.off = 0.0; self.at = at.max(self.at - 30.0); self.snapped = Some((q, b)); }
            _ => {
                self.snapped = None;
                // Belirsiz konum (kapali alan) sapma sayilmaz, en cok agir agir birikir.
                self.off += self.dt.clamp(0.0, 1.0) * if accuracy > 60.0 { 0.2 } else { 1.0 };
                return if self.off > 2.9 { self.off = 0.0; true } else { false };
            }
        }
        self.speak(speed);
        self.warn(speed);
        false
    }

    fn arrive(&mut self) {
        self.arrived = true;
        self.voice.push(match self.route.steps.last().unwrap().kind { Kind::ArriveRight => "x_hedef_sag", Kind::ArriveLeft => "x_hedef_sol", _ => "x_hedef" }.into());
    }
    fn speak(&mut self, speed: f64) {
        let i = self.next();
        let step = self.route.steps[i].clone();
        let left = step.at - self.at;
        let arrive = matches!(step.kind, Kind::Arrive | Kind::ArriveRight | Kind::ArriveLeft);
        if arrive && left < 25.0f64.max(speed * 1.5) { self.arrive(); return; }
        if self.spoken.0 != i {
            // Yeni adim: uzun duz yolda once "devam edin"
            self.spoken = (i, 0);
            if left > 3500.0 {
                let km = left / 1000.0;
                let k = [3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 30, 50, 100].iter().rev().find(|k| **k as f64 <= km + 0.3).unwrap_or(&3);
                self.voice.push(format!("f_{k}"));
            }
        }
        // Hizliyken daha erken: 2 km, 800 m, 300 m, "simdi"
        let now = (speed * 4.0).clamp(28.0, 110.0);
        let stage = if left <= now { 4 } else if left <= (speed * 11.0).clamp(160.0, 330.0) { 3 } else if left <= 850.0 && speed > 12.0 { 2 } else if left <= 2100.0 && speed > 22.0 { 1 } else { 0 };
        if stage <= self.spoken.1 { return; }
        // Bir onceki uyaridan hemen sonra tekrar etme.
        self.spoken.1 = stage;
        if arrive { if stage < 4 { self.voice.extend([distance_clip(left), "m_hedef".into()]); } return; }
        let clip = step.kind.clip();
        if stage == 4 { self.voice.push(format!("s_{clip}")); } else { self.voice.extend([distance_clip(left), format!("m_{clip}")]); }
        if stage >= 3 {
            if let Some(n) = self.route.steps.get(i + 1) {
                if n.at - step.at < 140.0 && !matches!(n.kind, Kind::Arrive | Kind::ArriveLeft | Kind::ArriveRight) {
                    self.voice.push(format!("a_{}", n.kind.clip()));
                    self.spoken.1 = 4;
                }
            }
        }
    }
    fn warn(&mut self, speed: f64) {
        while self.cam < self.route.cams.len() && self.route.cams[self.cam].0 < self.at { self.cam += 1; }
        if let Some(c) = self.route.cams.get(self.cam) {
            if c.0 - self.at < (speed * 15.0).clamp(150.0, 500.0) { self.voice.push("x_radar".into()); self.cam += 1; }
        }
        let ahead = Route::is_toll(self.route.span((self.at + 1000.0).min(self.route.meters)).flags);
        if ahead && !self.toll { self.voice.push("x_ucretli".into()); }
        self.toll = ahead;
        // Sinir asimi: %10 pay, bir kez; sinirin altina inince sifirlanir.
        let limit = self.limit() as f64;
        let kmh = speed * 3.6;
        if limit > 0.0 && kmh > limit * 1.1 + 2.0 { if !self.over { self.voice.push("x_hiz_asildi".into()); } self.over = true; }
        else if kmh <= limit { self.over = false; }
    }
    pub fn limit(&self) -> u8 { self.route.span(self.at).limit }
}

/// Alicinin yonune korlemesine guvenilmez: gidilen yolla uyusmuyorsa konumlardan hesaplanan yon kullanilir.
#[derive(Default)]
pub struct Course { anchor: Option<Pt>, deg: Option<f64>, bad: u8 }
impl Course {
    pub fn fix(&mut self, p: Pt, bearing: f64, speed: f64) -> f64 {
        let moved = self.anchor.map_or(0.0, |a| crate::data::distance(a, p));
        if self.anchor.is_none() || moved > 300.0 { self.anchor = Some(p); self.deg = None; }
        else if moved > 15.0 {
            let a = self.anchor.replace(p).unwrap();
            let c = ((p.0 as f64 - a.0 as f64).atan2(a.1 as f64 - p.1 as f64)).to_degrees().rem_euclid(360.0);
            if speed > 4.0 && bearing >= 0.0 { self.bad = if ((bearing - c + 540.0).rem_euclid(360.0) - 180.0).abs() > 60.0 { (self.bad + 1).min(6) } else { self.bad.saturating_sub(1) }; }
            self.deg = Some(c);
        }
        if bearing < 0.0 || self.bad >= 3 { self.deg.unwrap_or(-1.0) } else { bearing }
    }
}

/// Yeniden rota freni: ayni yerde durmadan hesaplayip konusmasin. Yeni rota tutmadikca aralik acilir.
#[derive(Default)]
pub struct Guard { last: Option<(Pt, f64)>, tries: usize, good: f64, said: Option<f64> }
impl Guard {
    /// now: saniye. Donen: None bekle; Some(true) hesapla ve soyle; Some(false) sessizce hesapla.
    pub fn check(&mut self, want: bool, on_route: bool, p: Pt, speed: f64, now: f64, dt: f64) -> Option<bool> {
        self.good = if on_route { self.good + dt } else { 0.0 };
        if self.good > 10.0 { self.tries = 0; }
        if !want { return None; }
        let i = self.tries.min(4);
        match self.last {
            _ if speed < 1.5 => return None, // dururken konum gezinir
            Some((q, t)) if i > 0 && (crate::data::distance(p, q) < [0.0, 40.0, 100.0, 200.0, 400.0][i] || now - t < [0.0, 4.0, 10.0, 20.0, 40.0][i]) => return None,
            _ => {}
        }
        self.last = Some((p, now));
        self.tries += 1;
        let say = self.said.map_or(true, |t| now - t > 45.0);
        if say { self.said = Some(now); }
        Some(say)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::{Span, Step};
    /// Doguya 3 km duz, sonra hedef; 2 km'de saga donus adimi.
    fn route() -> Route {
        let y = 800_000_000;
        let m = crate::data::meters_per_unit(y);
        let pts: Vec<Pt> = (0..=30).map(|i| (1_200_000_000 + (i as f64 * 100.0 / m) as i32, y)).collect();
        let dist: Vec<f64> = (0..=30).map(|i| i as f64 * 100.0).collect();
        Route { pts, dist, meters: 3000.0, seconds: 200.0, steps: vec![Step { at: 2000.0, kind: Kind::Right, road: "A".into() }, Step { at: 3000.0, kind: Kind::Arrive, road: String::new() }],
            spans: vec![Span { at: 0.0, limit: 50, speed: 50, flags: 0, name: String::new() }], ..Default::default() }
    }
    fn at(r: &Route, d: f64, side: f64) -> Pt { let m = crate::data::meters_per_unit(r.pts[0].1); (r.pts[0].0 + (d / m) as i32, r.pts[0].1 + (side / m) as i32) }
    #[test]
    fn announces_in_order_and_arrives() {
        let r = route();
        let mut n = Nav::new(r.clone(), false);
        let mut said = vec![];
        for i in 0..=215 { assert!(!n.update(at(&r, i as f64 * 14.0, 3.0), 14.0, 90.0, 5.0)); said.append(&mut n.voice); }
        assert!(n.arrived);
        let say = said.join(" ");
        assert_eq!(say, "x_basla d_800 m_sag d_150 m_sag s_sag d_800 m_hedef d_150 m_hedef x_hedef", "{say}");
    }
    #[test]
    fn leaving_the_route_asks_for_reroute() {
        let r = route();
        let mut n = Nav::new(r.clone(), true);
        n.update(at(&r, 100.0, 0.0), 14.0, 90.0, 5.0);
        let hits: Vec<bool> = (0..4).map(|i| n.update(at(&r, 120.0, 100.0 + i as f64 * 14.0), 14.0, 180.0, 5.0)).collect();
        assert_eq!(hits[..3], [false, false, true]);
    }
    #[test]
    fn guard_stops_reroute_loops() {
        let r = route();
        let mut g = Guard::default();
        // Dururken hic; yol disinda ilerlerken aralik acilir, 45 saniyede birden sik konusulmaz.
        assert!((0..100).all(|i| g.check(true, false, at(&r, (i % 3) as f64 * 20.0, 60.0), 0.3, i as f64, 1.0).is_none()));
        let l: Vec<bool> = (0..120).filter_map(|i| g.check(true, false, at(&r, i as f64 * 8.0, 60.0), 8.0, 100.0 + i as f64, 1.0)).collect();
        assert!(l.len() <= 6 && l.iter().filter(|s| **s).count() <= 3, "{l:?}");
    }
    #[test]
    fn frozen_bearing_is_ignored() {
        let r = route();
        let mut c = Course::default();
        let l: Vec<f64> = (0..20).map(|i| c.fix(at(&r, i as f64 * 14.0, 0.0), 200.0, 14.0)).collect();
        assert!((l[19] - 90.0).abs() < 2.0, "{l:?}");
        let mut c = Course::default();
        assert!((0..20).all(|i| c.fix(at(&r, i as f64 * 14.0, 0.0), 85.0, 14.0) == 85.0));
    }
    #[test]
    fn parking_beside_the_goal_arrives() {
        let r = route();
        let mut n = Nav::new(r.clone(), true);
        n.update(at(&r, 2900.0, 0.0), 5.0, 90.0, 5.0);
        assert!(!n.update(at(&r, 2990.0, 20.0), 5.0, 270.0, 5.0));
        assert!(n.arrived);
        // Hedefin ustundeyken hesaplanan tek noktalik rota
        let mut one = r.clone();
        (one.pts, one.dist, one.meters) = (vec![r.pts[30]], vec![0.0], 0.0);
        one.steps = vec![Step { at: 0.0, kind: Kind::Arrive, road: String::new() }];
        let mut n = Nav::new(one, true);
        assert!(!n.update(at(&r, 3000.0, 0.0), 0.0, -1.0, 5.0));
        assert!(n.arrived);
    }
    #[test]
    fn warns_once_when_speeding() {
        let r = route();
        let mut n = Nav::new(r.clone(), true);
        for i in 0..10 { n.update(at(&r, i as f64 * 20.0, 0.0), 20.0, 90.0, 5.0); }
        assert_eq!(n.voice.iter().filter(|v| *v == "x_hiz_asildi").count(), 1);
    }
    #[test]
    fn every_clip_exists() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../android/assets/ses");
        let kinds = [Kind::Right, Kind::Left, Kind::SlightRight, Kind::SlightLeft, Kind::SharpRight, Kind::SharpLeft, Kind::UTurn, Kind::KeepRight, Kind::KeepLeft, Kind::Exit, Kind::ExitLeft, Kind::Merge, Kind::Motorway, Kind::Ferry];
        let mut names: Vec<String> = kinds.iter().copied().chain((1..=9).map(Kind::Round)).flat_map(|k| ["m", "s", "a"].map(|p| format!("{p}_{}", k.clip()))).collect();
        names.extend((0..20_000).step_by(25).map(|d| distance_clip(d as f64)));
        names.extend(["x_basla", "x_hedef", "x_hedef_sag", "x_hedef_sol", "x_radar", "x_ucretli", "x_hiz_asildi", "x_yeniden", "x_rota_yok", "m_hedef"].map(String::from));
        names.extend([3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 30, 50, 100].map(|k| format!("f_{k}")));
        for n in names { assert!(dir.join(format!("{n}.mp3")).exists(), "{n} yok"); }
    }
}
