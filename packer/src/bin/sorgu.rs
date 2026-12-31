//! Uretilen haritada arama ve rota dener.  sorgu <chm> ara "metin" [enlem boylam] | rota lat lon lat lon [ucretsiz]
use carharita::{data::section, route::Router, search::Search};
use packer::geom::project;
fn latlon(p: (i32, i32)) -> (f64, f64) {
    let (x, y) = (p.0 as f64 / 2147483648.0, p.1 as f64 / 2147483648.0);
    ((std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees(), x * 360.0 - 180.0)
}
fn lerp(r: &carharita::route::Route, i: usize, at: f64) -> (i32, i32) {
    if i == 0 { return r.pts[0]; }
    let (a, b, l) = (r.pts[i - 1], r.pts[i], r.dist[i] - r.dist[i - 1]);
    let t = if l > 0.0 { ((at - r.dist[i - 1]) / l).clamp(0.0, 1.0) } else { 1.0 };
    (a.0 + ((b.0 - a.0) as f64 * t) as i32, a.1 + ((b.1 - a.1) as f64 * t) as i32)
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = |i: usize| a[i].parse::<f64>().unwrap();
    let t = std::time::Instant::now();
    if a[2] == "ara" {
        let s = Search::new(section(&a[1], 0).unwrap().unwrap());
        let near = if a.len() > 5 { project(f(5), f(4)) } else { project(28.98, 41.04) };
        let t = std::time::Instant::now();
        let h = s.find(&a[3], near, 6);
        println!("\"{}\" ({:.1} ms)", a[3], t.elapsed().as_secs_f32() * 1e3);
        for x in h { let g = latlon(x.pos); println!("   {:<38} {:<44} {:>6.1} km  [{}]  {:.5} {:.5}", x.name, x.place, x.meters / 1000.0, x.class, g.0, g.1); }
    } else if a[2] == "mah" {
        // Mahalle aramasi olcumu; satir: il, ad, enlem, boylam. "<ad> mahallesi" (yakindan) ve "<ad> mahallesi <il>" (uzaktan)
        let s = Search::new(section(&a[1], 0).unwrap().unwrap());
        let mut by: std::collections::BTreeMap<String, [u32; 3]> = Default::default();
        for r in std::fs::read_to_string(&a[3]).unwrap().lines() {
            let c: Vec<&str> = r.split('\t').collect();
            let p = project(c[3].parse().unwrap(), c[2].parse().unwrap());
            let ok = |q: String, from, top: usize| s.find(&q, from, 25).into_iter().take(top).any(|h| h.class < 16 && carharita::data::distance(h.pos, p) < 4000.0);
            let e = by.entry(c[0].into()).or_default();
            e[0] += 1;
            let (x, y) = (ok(format!("{} mahallesi", c[1]), p, 3), ok(format!("{} mahallesi {}", c[1], c[0]), project(28.98, 41.04), 5));
            e[1] += x as u32; e[2] += y as u32;
            if a.len() > 4 && !(x && y) { println!("  {} {}: yakin {x}, uzak {y}", c[0], c[1]); }
        }
        let t = by.values().fold([0; 3], |t, v| [t[0] + v[0], t[1] + v[1], t[2] + v[2]]);
        println!("toplam {}: yakindan {}, uzaktan {}", t[0], t[1], t[2]);
        for (k, v) in by { print!("{k} {}/{}/{}  ", v[1], v[2], v[0]); }
        println!();
    } else if a[2] == "iz" {
        // Emulator surusu icin: saniyede bir nokta (enlem boylam)
        let r = Router::open(&a[1]).unwrap().find(project(f(4), f(3)), project(f(6), f(5)), -1.0, false, 1).remove(0);
        let mut at = 0.0;
        while at < r.meters { let i = r.dist.partition_point(|&d| d < at).min(r.pts.len() - 1); let p = lerp(&r, i, at); let (la, lo) = latlon(p); println!("{la:.6} {lo:.6}"); at += r.span(at).speed as f64 / 3.6; }
    } else if a[2] == "sap" {
        // Surucu bilerek baska yola girer: ne kadar surede yeni rota gelir, yeni rota geri dondurur mu?
        use carharita::{data::distance, nav::Nav};
        let r = Router::open(&a[1]).unwrap();
        let cities = [(41.0370, 28.9850), (39.9208, 32.8541), (38.4237, 27.1428), (37.0000, 35.3213), (37.8746, 32.4932), (37.0660, 37.3781)];
        let mut seed = 11u64;
        let mut rnd = |n: f64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 100_000) as f64 / 100_000.0 * n };
        let (mut secs, mut meters, mut never, mut back, mut lost) = (vec![], vec![], 0, 0, 0);
        while secs.len() < 200 && t.elapsed().as_secs() < 50 {
            let c = cities[rnd(6.0) as usize];
            let mut p = || project(c.1 + rnd(0.14) - 0.07, c.0 + rnd(0.10) - 0.05);
            let (s, b, w) = (p(), p(), p());
            let (Some(x), Some(y)) = (r.find(s, b, -1.0, false, 1).into_iter().next(), r.find(s, w, -1.0, false, 1).into_iter().next()) else { continue };
            let mut nav = Nav::new(x, true);
            let (mut at, mut left, mut clock) = (0.0, None, 0.0);
            let mut hit = None;
            while at < y.meters - 30.0 {
                let i = y.dist.partition_point(|&d| d < at).min(y.pts.len() - 1);
                let v = y.span(at).speed as f64 / 3.6 * 0.8;
                let q = lerp(&y, i, at);
                let n = lerp(&y, y.dist.partition_point(|&d| d < at + 5.0).min(y.pts.len() - 1), at + 5.0);
                let h = ((n.0 - q.0) as f64).atan2((q.1 - n.1) as f64).to_degrees().rem_euclid(360.0);
                if left.is_none() && nav.route.locate(q, nav.at, 500.0).map_or(true, |l| l.1 > 8.0) { left = Some((clock, at)); }
                if nav.update(q, v, h, 6.0) { hit = Some((q, h)); break; }
                if nav.arrived { break; }
                clock += 1.0; at += v;
            }
            if nav.arrived || left.is_none() { continue; }
            let Some((q, h)) = hit else { never += 1; continue };
            let l = left.unwrap();
            secs.push(clock - l.0); meters.push(at - l.1);
            let Some(z) = r.onward(q, b, h, false) else { lost += 1; continue };
            // Yeni rotanin ilk 25 metresi gidis yonunde mi?
            if let Some(e) = z.pts.iter().find(|e| distance(q, **e) > 25.0) { let d = ((e.0 - q.0) as f64).atan2((q.1 - e.1) as f64).to_degrees(); if ((d - h + 540.0).rem_euclid(360.0) - 180.0).abs() > 120.0 { back += 1; if back <= 12 { let (w, g) = (latlon(q), latlon(b)); println!("  geri: yon {h:.0} yeni {:.0} | {:.5} {:.5} -> {:.5} {:.5} | ilk nokta {:.0} m, {:.1} km, ilk adim {:?} {:.0} m, hiz {}", d.rem_euclid(360.0), w.0, w.1, g.0, g.1, distance(q, z.pts[0]), z.meters / 1000.0, z.steps[0].kind, z.steps[0].at, z.span(0.0).speed); } } }
        }
        secs.sort_by(f64::total_cmp); meters.sort_by(f64::total_cmp);
        let n = secs.len();
        println!("{n} sapma: ortanca {:.0} sn / {:.0} m, %95 {:.0} sn / {:.0} m, en uzun {:.0} sn; algilanmayan {never}, rotasiz {lost}, geri donduren {back}", secs[n / 2], meters[n / 2], secs[n * 95 / 100], meters[n * 95 / 100], secs[n - 1]);
    } else if a[2] == "dongu" {
        // Kotu kosullarda kac kez "yeniden hesaplaniyor" denir? once: frensiz (0.9), sonra: frenli
        use carharita::nav::{Course, Guard, Nav};
        let r = Router::open(&a[1]).unwrap();
        let cities = [(38.9805, 33.8435), (38.3687, 34.0370), (39.9208, 32.8541), (37.8746, 32.4932)];
        for (name, kind) in [("yoldan 60 m uzakta park", 0), ("donmus yon", 1), ("25 m kayan konum, saniyede 5", 2), ("yolu 45 m yandan izleyen", 3), ("saglam alici", 4)] {
            let mut sum = [(0, 0); 2];
            for (g, s) in sum.iter_mut().enumerate() {
                let mut seed = 5u64;
                let mut rnd = |n: f64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 100_000) as f64 / 100_000.0 * n };
                for k in 0..20 {
                    let c = cities[k % 4];
                    let mut p = || project(c.1 + rnd(0.05) - 0.025, c.0 + rnd(0.04) - 0.02);
                    let (from, to) = (p(), p());
                    let Some(x) = r.find(from, to, -1.0, false, 1).into_iter().next() else { continue };
                    let (mut nav, mut guard, mut course) = (Nav::new(x.clone(), true), Guard::default(), Course::default());
                    let hz = if kind == 2 { 5.0 } else { 1.0 };
                    let mut d = 0.0;
                    for i in 0..(180.0 * hz) as usize {
                        let now = i as f64 / hz;
                        if d >= x.meters - 60.0 || nav.arrived { break; }
                        let j = x.dist.partition_point(|&e| e < d).min(x.pts.len() - 1);
                        let (q, n) = (lerp(&x, j, d), lerp(&x, x.dist.partition_point(|&e| e < d + 5.0).min(x.pts.len() - 1), d + 5.0));
                        let h = ((n.0 - q.0) as f64).atan2((q.1 - n.1) as f64).to_degrees().rem_euclid(360.0);
                        let m = carharita::data::meters_per_unit(q.1);
                        let (wx, wy) = ((now * 0.21 + k as f64).sin(), (now * 0.13 + k as f64).cos());
                        let side = |a: f64| ((h + 90.0).to_radians().sin() * a, -(h + 90.0).to_radians().cos() * a);
                        let ((dx, dy), v, hh) = match kind { 0 => { let o = side(60.0); ((o.0 + wx * 10.0, o.1 + wy * 10.0), 0.3, -1.0) } 1 => ((wx * 5.0, wy * 5.0), 11.0, 137.0), 2 => ((wx * 18.0, wy * 18.0), 11.0, (h + wx * 20.0).rem_euclid(360.0)), 3 => (side(45.0), 11.0, h), _ => ((wx * 5.0, wy * 5.0), 11.0, h) };
                        let q = (q.0 + (dx / m) as i32, q.1 + (dy / m) as i32);
                        let hh = if g == 1 { nav.dt = 1.0 / hz; course.fix(q, hh, v) } else { hh };
                        let hh = if v > 2.0 { hh } else { -1.0 };
                        let want = nav.update(q, v, hh, 6.0);
                        let go = if g == 1 { guard.check(want, nav.snapped.is_some(), q, v, now, 1.0 / hz) } else if want { Some(true) } else { None };
                        if let Some(say) = go { s.0 += 1; s.1 += say as u32; if let Some(z) = r.onward(q, to, hh, false) { nav = Nav::new(z, true); } }
                        if v > 1.0 { d += v / hz; }
                    }
                }
            }
            println!("{name}: hesap {} -> {}, sesli {} -> {} (20 surus, en cok 3 dk)", sum[0].0, sum[1].0, sum[0].1, sum[1].1);
        }
    } else if a[2] == "sur" {
        // Rastgele rotalari bastan sona sur: sapma, eksik varis veya asiri konusma var mi?
        use carharita::{nav::Nav, route::Kind};
        let r = Router::open(&a[1]).unwrap();
        let cities = [(41.0370, 28.9850), (39.9208, 32.8541), (38.4237, 27.1428), (36.8969, 30.7133), (37.0000, 35.3213), (39.7767, 30.5206), (37.8746, 32.4932), (41.0027, 39.7168), (37.0660, 37.3781), (40.1885, 29.0610), (38.3552, 38.3095), (39.9043, 41.2679)];
        let mut seed = 7u64;
        let mut rnd = |n: f64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 100_000) as f64 / 100_000.0 * n };
        let (mut n, mut lost, mut missed, mut none, mut km, mut clips, mut worst) = (0, 0, 0, 0, 0.0, 0, 0.0f64);
        while n < 200 && t.elapsed().as_secs() < 50 {
            let c = cities[rnd(12.0) as usize];
            let mut p = || project(c.1 + rnd(0.16) - 0.08, c.0 + rnd(0.12) - 0.06);
            let (a, b) = (p(), p());
            n += 1;
            let t = std::time::Instant::now();
            let Some(x) = r.find(a, b, -1.0, false, 1).into_iter().next() else { none += 1; let (s, e) = (latlon(a), latlon(b)); println!("rotasiz: {:.5} {:.5} {:.5} {:.5}", s.0, s.1, e.0, e.1); continue };
            worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
            assert!(x.steps.windows(2).all(|w| w[0].at <= w[1].at + 0.01));
            let mut nav = Nav::new(x.clone(), true);
            let (mut at, mut off) = (0.0, 0);
            while at < x.meters && !nav.arrived {
                let i = x.dist.partition_point(|&d| d < at).min(x.pts.len() - 1);
                let v = x.span(at).speed as f64 / 3.6;
                let q = lerp(&x, i, at);
                let next = lerp(&x, x.dist.partition_point(|&d| d < at + 5.0).min(x.pts.len() - 1), (at + 5.0).min(x.meters));
                let h = ((next.0 - q.0) as f64).atan2((q.1 - next.1) as f64).to_degrees().rem_euclid(360.0);
                // Gercekci GPS: 6 m'ye kadar kayma, 12 dereceye kadar yon hatasi
                let g = 6.0 / carharita::data::meters_per_unit(q.1);
                let e = |n: f64| (at * n).sin();
                let q = (q.0 + (e(0.013) * g) as i32, q.1 + (e(0.0171) * g) as i32);
                let hh = (h + e(0.031) * 12.0).rem_euclid(360.0);
                if nav.update(q, v, hh, 6.0) { off += 1; let w = latlon(q); println!("  {at:.0} m, hiz {v:.0}, yon {hh:.0}, eslesen {:.0} m, {:?} | {:.5} {:.5}", nav.at, nav.route.locate(q, nav.at, 300.0).map(|h| (h.0 as i32, h.1 as i32, h.3 as i32)), w.0, w.1); }
                at += v;
            }
            nav.update(*x.pts.last().unwrap(), 3.0, -1.0, 5.0);
            if off > 0 { lost += 1; let (s, e) = (latlon(a), latlon(b)); println!("sapma sandi: {:.5} {:.5} {:.5} {:.5}", s.0, s.1, e.0, e.1); }
            if !nav.arrived { missed += 1; let (s, e) = (latlon(a), latlon(b)); println!("varmadi ({:.0}/{:.0}): {:.5} {:.5} {:.5} {:.5}", nav.at, x.meters, s.0, s.1, e.0, e.1); }
            assert!(matches!(x.steps.last().unwrap().kind, Kind::Arrive | Kind::ArriveLeft | Kind::ArriveRight));
            km += x.meters / 1000.0; clips += nav.voice.len();
        }
        println!("{n} rota, {km:.0} km; rotasiz {none}, yanlis sapma {lost}, varmayan {missed}; km basina {:.1} ses parcasi; en uzun hesap {worst:.0} ms", clips as f64 / km);
    } else {
        let r = Router::open(&a[1]).unwrap();
        eprintln!("yukleme {:.1}s", t.elapsed().as_secs_f32());
        let t = std::time::Instant::now();
        let l = r.find(project(f(4), f(3)), project(f(6), f(5)), -1.0, a.len() > 7, 3);
        println!("{} rota, {:.1} ms", l.len(), t.elapsed().as_secs_f32() * 1e3);
        for (i, x) in l.iter().enumerate() {
            println!("#{i}: {:.1} km, {:.0} dk, ucretli={} radar={} adim={}", x.meters / 1000.0, x.seconds / 60.0, x.toll, x.cams.len(), x.steps.len());
            if i == 0 { let mut p = 0.0; for s in x.steps.iter().take(45) { println!("   {:>7.2} km  {:?}  {}", (s.at - p) / 1000.0, s.kind, s.road); p = s.at; } }
        }
    }
}
