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
	// Boils up in two streams behind the propellers and calms down soon.
	float churn = smoothstep(8.5 + back * 9.0, 2.0, abs(abs(side) - 2.5)) * (0.25 + 0.75 * exp(-back * 7.0)) * (1.0 - back);
	float arm = abs(side) - (8.0 + back * 34.0);
	float arms = exp(-arm * arm / (3.0 + back * 26.0)) * pow(1.0 - back, 1.6) * 0.55;
	float thread = froth + patches * 0.45;
	float foam = max(churn, arms) * smoothstep(0.80 - 0.32 * churn, 1.10 - 0.25 * churn, thread);
	// Air under the surface, a pale green that lasts longer than the foam.
	float milk = churn * 0.42;
	float edge = smoothstep(0.0, 0.03, back) * smoothstep(1.0, 0.7, back);
	float white = clamp(foam, 0.0, 0.8);
	ALBEDO = mix(vec3(0.16, 0.42, 0.42), vec3(0.80, 0.87, 0.87), white / max(white + milk * (1.0 - white), 0.001));
	ALPHA = (white + milk * (1.0 - white)) * edge * strength;
	ROUGHNESS = mix(0.2, 0.8, white);
	SPECULAR = 0.3;
}
