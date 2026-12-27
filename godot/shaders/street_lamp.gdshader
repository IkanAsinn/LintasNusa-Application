// Mast, arm and lens of the lamps along large roads. UV2.x = 1 is the lens.
shader_type spatial;

global uniform float night;

void fragment() {
	float on = smoothstep(0.20, 0.32, night);
	ALBEDO = mix(COLOR.rgb * COLOR.rgb, vec3(0.7), UV2.x);
	ROUGHNESS = mix(0.5, 0.2, UV2.x);
	METALLIC = 0.3 * (1.0 - UV2.x);
	EMISSION = vec3(1.0, 0.86, 0.62) * 5.0 * on * UV2.x;
}
