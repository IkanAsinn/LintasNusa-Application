// White water behind a ship: churned up at the propellers, two arms that
// spread, and calm streaks in between. A flat sheet that rides with the ship,
// so the foam is taken from the world and stays behind.
shader_type spatial;
render_mode blend_mix, depth_draw_never, cull_disabled;

global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;
instance uniform float strength : hint_range(0.0, 1.0) = 0.0;

varying vec2 place;

void vertex() {
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

void fragment() {
	// 0 at the ship, 1 at the end; and metres from the middle.
	float back = UV.y;
	float side = (UV.x - 0.5) * 90.0;
	float froth = texture(surface_noise, place / 9.0 + TIME * 0.01).b * 0.6 + texture(surface_noise, place / 3.1).a * 0.4;
	float patches = texture(surface_noise, place / 41.0 - TIME * 0.006).r;
	float churn = smoothstep(9.5 + back * 10.0, 3.0, abs(side)) * pow(1.0 - back, 1.6);
	float arm = abs(side) - (8.0 + back * 34.0);
	float arms = exp(-arm * arm / (3.0 + back * 26.0)) * pow(1.0 - back, 1.2) * 0.75;
	float foam = max(churn, arms) * smoothstep(0.75 - 0.5 * churn, 1.05 - 0.4 * churn, froth + patches * 0.45);
	float edge = smoothstep(0.0, 0.03, back) * smoothstep(1.0, 0.7, back);
	ALBEDO = vec3(0.82, 0.88, 0.88);
	ALPHA = clamp(foam, 0.0, 0.85) * edge * strength;
	ROUGHNESS = 0.8;
	SPECULAR = 0.3;
}
