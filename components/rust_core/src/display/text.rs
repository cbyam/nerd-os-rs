//! The texts of the display (port of the formatting in
//! `main/displays/displayDriver.cpp`): the same strings as before, so the
//! screens look the same. Kept apart from the LVGL code to be testable on
//! the host. The C++ code formatted into 20-byte buffers; [`fit20`] keeps
//! that cut where a value could be longer.

/// `snprintf(buf, 20, ...)`: at most 19 bytes.
pub fn fit20(mut s: String) -> String {
    if s.len() > 19 {
        let mut n = 19;
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        s.truncate(n);
    }
    s
}

/// `formatHashrate()`: GH/s without decimals from 10000 on, else one.
pub fn hashrate(ghs: f32) -> String {
    if ghs >= 10000.0 {
        format!("{}", (ghs + 0.5) as i32)
    } else {
        format!("{:.1}", ghs)
    }
}

/// The hashrate and its unit, for the screens that draw the unit as a
/// label: GH/s as [`hashrate`] below 1000 GH/s, TH/s with two decimals from
/// there.
pub fn hashrate_scaled(ghs: f32) -> (String, &'static str) {
    if ghs >= 1000.0 {
        (format!("{:.2}", ghs / 1000.0), "TH/s")
    } else {
        (hashrate(ghs), "GH/s")
    }
}

/// The two color bytes of pixel (`x`, `y`) of a `w`×`h` LVGL image (true
/// color, with or without an alpha byte per pixel), in the byte order LVGL
/// keeps colors in; None outside the image or for another format.
pub fn image_pixel(data: &[u8], w: usize, h: usize, x: usize, y: usize) -> Option<[u8; 2]> {
    if x >= w || y >= h || w * h == 0 {
        return None;
    }
    let bpp = data.len() / (w * h);
    if !(2..=3).contains(&bpp) {
        return None;
    }
    let i = (y * w + x) * bpp;
    Some([*data.get(i)?, *data.get(i + 1)?])
}

/// An RGB565 color with `tint` (0xRRGGBB) laid over it at `opa` of 255, as
/// LVGL 8 recolors an image (`lv_color_mix()` at 16 bits: per channel, then
/// rounded with `LV_UDIV255`).
pub fn tint565(c: u16, tint: u32, opa: u8) -> u16 {
    let t = ((tint >> 19) & 0x1f, (tint >> 10) & 0x3f, (tint >> 3) & 0x1f);
    let c = (
        u32::from(c >> 11),
        u32::from((c >> 5) & 0x3f),
        u32::from(c & 0x1f),
    );
    let (m, n) = (u32::from(opa), 255 - u32::from(opa));
    let mix = |a: u32, b: u32| ((a * m + b * n + 128) * 0x8081) >> 23;
    ((mix(t.0, c.0) << 11) | (mix(t.1, c.1) << 5) | mix(t.2, c.2)) as u16
}

/// J/TH from watts and GH/s ("n/a" without hashrate).
pub fn efficiency(power: f32, ghs: f32) -> String {
    let th = ghs / 1000.0;
    let e = if th > 0.0 { power / th } else { 10000.0 };
    if e < 10000.0 {
        format!("{:.1}", e)
    } else {
        "n/a".into()
    }
}

/// `%.3fW`
pub fn watts(power: f32) -> String {
    format!("{:.3}W", power)
}

/// The uptime as "Xd Xh Xm Xs".
pub fn uptime(seconds: i64) -> String {
    let s = seconds.max(0);
    let (d, rest) = (s / 86400, s % 86400);
    fit20(format!(
        "{}d {}h {}m {}s",
        d,
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}

/// The fan setting of the settings page: AUTO, PID or the manual percent.
pub fn fan_setting(mode: i32, manual_speed: u16) -> String {
    match mode {
        1 => "AUTO".into(),
        2 => "PID".into(),
        _ => format!("{manual_speed}"),
    }
}

/// `%.0f` (the C rounding of the temperature).
pub fn degrees(t: f32) -> String {
    format!("{:.0}", t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tints_like_lvgl() {
        // the Generic theme's white at 100: the Raw Images' light gray
        // (27, 55, 27) goes to (29, 58, 29)
        let gray = (27 << 11) | (55 << 5) | 27;
        assert_eq!(tint565(gray, 0xffffff, 100), (29 << 11) | (58 << 5) | 29);
        // no opacity leaves it, full opacity is the tint
        assert_eq!(tint565(gray, 0xffffff, 0), gray);
        assert_eq!(tint565(gray, 0x000000, 255), 0);
        assert_eq!(tint565(0, 0xffffff, 255), 0xffff);
    }

    #[test]
    fn image_pixels() {
        // 2×2, true color with alpha: 3 bytes a pixel
        let a = [1, 2, 255, 3, 4, 255, 5, 6, 255, 7, 8, 255];
        assert_eq!(image_pixel(&a, 2, 2, 1, 1), Some([7, 8]));
        assert_eq!(image_pixel(&a, 2, 2, 0, 1), Some([5, 6]));
        // without alpha: 2 bytes a pixel
        let b = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(image_pixel(&b, 2, 2, 1, 0), Some([3, 4]));
        // outside, empty, unknown format
        assert_eq!(image_pixel(&a, 2, 2, 2, 0), None);
        assert_eq!(image_pixel(&[], 0, 0, 0, 0), None);
        assert_eq!(image_pixel(&[0; 16], 2, 2, 0, 0), None);
    }

    #[test]
    fn like_the_former_snprintf() {
        assert_eq!(hashrate(11172.4), "11172");
        assert_eq!(hashrate(11172.5), "11173");
        assert_eq!(hashrate(9968.62), "9968.6");
        assert_eq!(hashrate(0.0), "0.0");
        assert_eq!(hashrate_scaled(5620.53), ("5.62".into(), "TH/s"));
        assert_eq!(hashrate_scaled(1000.0), ("1.00".into(), "TH/s"));
        assert_eq!(hashrate_scaled(999.9), ("999.9".into(), "GH/s"));
        assert_eq!(hashrate_scaled(0.0), ("0.0".into(), "GH/s"));
        assert_eq!(efficiency(138.0, 10706.0), "12.9");
        assert_eq!(efficiency(5.0, 0.0), "n/a");
        assert_eq!(watts(137.0), "137.000W");
        assert_eq!(uptime(50), "0d 0h 0m 50s");
        assert_eq!(uptime(90061), "1d 1h 1m 1s");
        assert_eq!(fan_setting(1, 50), "AUTO");
        assert_eq!(fan_setting(2, 50), "PID");
        assert_eq!(fan_setting(0, 50), "50");
        assert_eq!(degrees(52.6), "53");
        assert_eq!(
            fit20("solo.ckpool.org.example.com".into()),
            "solo.ckpool.org.exa"
        );
    }
}
