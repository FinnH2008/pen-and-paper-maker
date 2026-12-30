fn main() {
    for c in ["Krieger", "Hexer", "Paladin", "Druide"] { let a = pnp_avatar::Appearance::for_class(c); for _ in 0..4 { std::hint::black_box(pnp_avatar::render(&a, 512, 768)); } }
}
