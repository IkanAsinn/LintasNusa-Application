// Plain parts: colour per vertex, roughness and metal in UV2.
shader_type spatial;

void fragment() {
	ALBEDO = COLOR.rgb;
	ROUGHNESS = UV2.x;
	METALLIC = UV2.y;
	SPECULAR = 0.4;
}
