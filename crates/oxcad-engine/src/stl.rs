use oxcad_model::Mesh;
use std::io::{self, Write};

/// Binary STL, in mm.
pub fn write_stl(mesh: &Mesh, out: &mut impl Write) -> io::Result<()> {
    // The header must not start with "solid": some readers would take the file for a text STL.
    let mut header = [0u8; 80];
    header[..9].copy_from_slice(b"Oxcad STL");
    out.write_all(&header)?;
    out.write_all(&(mesh.triangles.len() as u32).to_le_bytes())?;
    for triangle in &mesh.triangles {
        let [a, b, c] = triangle.map(|i| mesh.positions[i as usize]);
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
        let normal = if length > 0. { n.map(|x| x / length) } else { [0.; 3] };
        for value in [normal, a, b, c].iter().flatten() {
            out.write_all(&value.to_le_bytes())?;
        }
        out.write_all(&[0; 2])?;
    }
    Ok(())
}
