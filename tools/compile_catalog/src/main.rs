use std::path::PathBuf;

use compile_catalog::compile_files;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let min_path = PathBuf::from(
        args.next()
            .ok_or("usage: compile_catalog <data.min.json> <data.enus.json> <output.json.gz>")?,
    );
    let enus_path = PathBuf::from(
        args.next()
            .ok_or("usage: compile_catalog <data.min.json> <data.enus.json> <output.json.gz>")?,
    );
    let out_path = PathBuf::from(
        args.next()
            .ok_or("usage: compile_catalog <data.min.json> <data.enus.json> <output.json.gz>")?,
    );

    let report = compile_files(&min_path, &enus_path, &out_path)?;
    println!(
        "Compiled Season 16 catalog ({}) -> {} ({} bytes): classes={}, trees={}, boards={}, nodes={}, glyphs={}, items={}, affixes={}, tempering={}, item_sets={}, mercenaries={}, war_plans={}",
        report.game_data_version,
        out_path.display(),
        report.gzip_bytes,
        report.class_count,
        report.skill_tree_count,
        report.paragon_board_count,
        report.paragon_node_count,
        report.paragon_glyph_count,
        report.item_count,
        report.affix_count,
        report.tempering_recipe_count,
        report.item_set_count,
        report.mercenary_count,
        report.war_plan_count,
    );
    Ok(())
}
