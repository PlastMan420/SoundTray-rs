fn main() {
    embed_resource::compile("resources/SoundTray.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
