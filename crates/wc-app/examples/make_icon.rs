//! Gera `resources/app-icon.ico` a partir do SVG. Só é preciso rodar quando o
//! desenho mudar:
//!
//! ```powershell
//! cargo run -p wc-app --example make_icon
//! ```

use std::{error::Error, fs, path::Path};

use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Tree},
};

/// Tamanhos pedidos pelo Windows entre 100 % e 200 % de escala, e o grande.
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

fn main() -> Result<(), Box<dyn Error>> {
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let svg = fs::read_to_string(resources.join("app-icon.svg"))?;
    let tree = Tree::from_str(&svg, &Options::default())?;

    let images = SIZES
        .iter()
        .map(|&size| {
            let mut pixmap = Pixmap::new(size, size).ok_or("tamanho inválido")?;
            let scale = size as f32 / tree.size().width();
            resvg::render(
                &tree,
                Transform::from_scale(scale, scale),
                &mut pixmap.as_mut(),
            );
            // PNG só no tamanho grande; os demais vão como bitmap, o formato
            // aceito por qualquer ferramenta do Windows.
            let data = if size == 256 {
                pixmap.encode_png()?
            } else {
                bitmap(&pixmap)
            };
            Ok((size, data))
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;

    let target = resources.join("app-icon.ico");
    fs::write(&target, icon_file(&images))?;
    println!("{}", target.display());
    Ok(())
}

/// Bitmap de 32 bits como o formato ICO exige: sem cabeçalho de arquivo, altura
/// em dobro, linhas de baixo para cima e uma máscara de transparência ao final.
fn bitmap(pixmap: &Pixmap) -> Vec<u8> {
    let size = pixmap.width();
    let mut data = Vec::new();
    for value in [40, size, size * 2] {
        data.extend(value.to_le_bytes());
    }
    data.extend(1u16.to_le_bytes()); // planos
    data.extend(32u16.to_le_bytes()); // bits por pixel
    data.extend([0; 24]); // sem compressão; demais campos opcionais

    let rows = || pixmap.pixels().chunks_exact(size as usize).rev();
    for pixel in rows().flatten() {
        let color = pixel.demultiply();
        data.extend([color.blue(), color.green(), color.red(), color.alpha()]);
    }

    // Um bit por pixel (1 = transparente), com linhas múltiplas de 4 bytes.
    let mask_row = size.div_ceil(32) as usize * 4;
    for row in rows() {
        let mut bits = vec![0u8; mask_row];
        for (x, pixel) in row.iter().enumerate() {
            if pixel.alpha() == 0 {
                bits[x / 8] |= 0x80 >> (x % 8);
            }
        }
        data.extend(bits);
    }
    data
}

/// Monta o arquivo ICO: cabeçalho, índice e as imagens em sequência.
fn icon_file(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;

    let mut file = Vec::new();
    for value in [0, 1, images.len() as u16] {
        file.extend(value.to_le_bytes());
    }

    let mut offset = HEADER + ENTRY * images.len();
    for (size, data) in images {
        // No índice, zero representa 256.
        let side = u8::try_from(*size).unwrap_or(0);
        file.extend([side, side, 0, 0]);
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend((data.len() as u32).to_le_bytes());
        file.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }

    for (_, data) in images {
        file.extend_from_slice(data);
    }
    file
}
