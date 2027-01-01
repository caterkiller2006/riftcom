//! Icône de la zone de notification, commune au client et à l'application serveur (incluse par `#[path]`).
//! Windows réduit grossièrement une image trop grande : on lui donne directement la taille qu'il affiche.

/// Côté de l'image d'origine (RGBA brut).
const SOURCE: usize = 64;

/// L'icône à donner au système, depuis l'image de 64×64.
pub fn tray_icon(rgba: &'static [u8]) -> tauri::image::Image<'static> {
    let size = shown_size().clamp(16, SOURCE);
    tauri::image::Image::new_owned(shrink(rgba, size), size as u32, size as u32)
}

/// Taille des petites icônes sur l'écran de la barre des tâches (16 px à 100 %, 24 px à 150 %…).
#[cfg(windows)]
fn shown_size() -> usize {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
        fn GetDpiForWindow(window: isize) -> u32;
        fn GetDpiForSystem() -> u32;
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    }
    const SM_CXSMICON: i32 = 49;
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    // SAFETY : chaîne terminée par un zéro, valable pendant l'appel ; une fenêtre absente (0) donne un DPI de 0.
    let size = unsafe {
        let dpi = match GetDpiForWindow(FindWindowW(class.as_ptr(), std::ptr::null())) {
            0 => GetDpiForSystem(),
            dpi => dpi,
        };
        GetSystemMetricsForDpi(SM_CXSMICON, dpi)
    };
    usize::try_from(size).unwrap_or(0)
}

/// Ailleurs, le système réduit lui-même correctement.
#[cfg(not(windows))]
fn shown_size() -> usize {
    SOURCE
}

/// Réduit l'image en faisant la moyenne de la surface que couvre chaque nouveau pixel.
/// Les couleurs comptent selon leur opacité : sans cela, les bords transparents les assombriraient.
fn shrink(rgba: &[u8], size: usize) -> Vec<u8> {
    let step = SOURCE as f32 / size as f32;
    // Pixels d'origine couverts par le pixel `i`, avec la part couverte de chacun.
    let covered = |i: usize| {
        let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
        (from as usize..(to.ceil() as usize).min(SOURCE)).map(move |p| (p, to.min(p as f32 + 1.0) - from.max(p as f32)))
    };
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut color, mut alpha) = ([0.0f32; 3], 0.0f32);
            for (sy, part_y) in covered(y) {
                for (sx, part_x) in covered(x) {
                    let p = &rgba[(sy * SOURCE + sx) * 4..][..4];
                    let weight = part_x * part_y * f32::from(p[3]);
                    alpha += weight;
                    for (sum, &v) in color.iter_mut().zip(p) {
                        *sum += weight * f32::from(v);
                    }
                }
            }
            out.extend(color.map(|c| if alpha > 0.0 { (c / alpha).round() as u8 } else { 0 }));
            out.push((alpha / (step * step)).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shrunk_icon_keeps_its_color_and_its_coverage() {
        // Moitié gauche bleue et opaque, moitié droite transparente (et noire).
        let image: Vec<u8> = (0..SOURCE * SOURCE).flat_map(|i| if i % SOURCE < 32 { [10, 200, 240, 255] } else { [0; 4] }).collect();
        for size in [16, 20, 24, 28, 32, 40, 48, 64] {
            let small = shrink(&image, size);
            assert_eq!(small.len(), size * size * 4);
            assert_eq!(small[..4], [10, 200, 240, 255], "taille {size}");
            assert_eq!(small[(size - 1) * 4..][..4], [0; 4], "taille {size}");
        }
        // 64 / 21 : le pixel du milieu est à moitié couvert, sans que sa couleur s'assombrisse.
        let middle = &shrink(&image, 21)[10 * 4..][..4];
        assert_eq!(middle[..3], [10, 200, 240]);
        assert!((126..=129).contains(&middle[3]), "{middle:?}");
        assert_eq!(shrink(&image, SOURCE), image);
    }
}
