//! Prints a texture's header and sprite frames, for debugging.
//! Usage: texinfo <wallpaper dir> <assets dir> <texture name>...

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let project = wallpapr_formats::Project::load(std::path::Path::new(&args[1])).expect("project");
    let vfs = wallpapr_formats::Vfs::new(&project, Some(args[2].clone().into())).expect("vfs");
    let mut names: Vec<String> = Vec::new();
    for arg in &args[3..] {
        if arg.ends_with(".json") {
            let m =
                wallpapr_formats::material::MaterialData::parse(&vfs.read(arg).expect("material"))
                    .expect("material json");
            for p in &m.passes {
                println!(
                    "{arg}: shader {} blending {} combos {:?} textures {:?}",
                    p.shader, p.blending, p.combos, p.textures
                );
                names.extend(
                    p.textures
                        .iter()
                        .flatten()
                        .filter(|t| !t.starts_with("_rt_"))
                        .cloned(),
                );
            }
        } else {
            names.push(arg.clone());
        }
    }
    for name in &names {
        let path = if name.ends_with(".tex") {
            name.clone()
        } else {
            format!("materials/{name}.tex")
        };
        match vfs
            .read(&path)
            .map(|b| wallpapr_formats::tex::TexFile::parse(&b))
        {
            Ok(Ok(t)) => println!(
                "{name}: {:?} {:?} texture {:?} image {:?} mips {} frames {} first {:?}",
                t.format,
                t.payload,
                t.texture_size,
                t.image_size,
                t.mipmaps.len(),
                t.frames.len(),
                t.frames.first()
            ),
            Ok(Err(e)) => println!("{name}: {e}"),
            Err(e) => println!("{name}: {e}"),
        }
    }
}
