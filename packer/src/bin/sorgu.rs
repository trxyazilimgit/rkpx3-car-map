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
    } else if a[2] == "iz" {
        // Emulator surusu icin: saniyede bir nokta (enlem boylam)
        let r = Router::open(&a[1]).unwrap().find(project(f(4), f(3)), project(f(6), f(5)), -1.0, false, 1).remove(0);
        let mut at = 0.0;
        while at < r.meters { let i = r.dist.partition_point(|&d| d < at).min(r.pts.len() - 1); let p = lerp(&r, i, at); let (la, lo) = latlon(p); println!("{la:.6} {lo:.6}"); at += r.span(at).speed as f64 / 3.6; }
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
                off += nav.update(q, v, h, 5.0) as u32;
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
