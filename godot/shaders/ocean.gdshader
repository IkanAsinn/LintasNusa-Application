// Sea with ripples from two moving noise layers, real reflections of the sky,
// shallow water that shows the bottom, and foam along the beach. Everything
// repeats within 512 m, the step in which the floating origin moves.
shader_type spatial;
render_mode depth_draw_always, cull_disabled;

uniform sampler2D depth_texture : hint_depth_texture, filter_nearest, repeat_disable;
uniform sampler2D screen_texture : hint_screen_texture, filter_linear_mipmap, repeat_disable;
global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;
global uniform float rain;
uniform vec3 deep : source_color = vec3(0.010, 0.085, 0.115);
uniform vec3 shallow : source_color = vec3(0.10, 0.42, 0.40);
uniform float swell = 0.16;

varying vec2 place;

const float UNIT_WAVE = 6.28318530718 / 512.0;

vec3 wave(vec2 waves, float height, vec2 p) {
	vec2 k = waves * UNIT_WAVE;
	float speed = sqrt(9.81 * length(k));
	float phase = dot(k, p) - TIME * speed;
	return vec3(k * cos(phase), sin(phase)) * height;
}

float ripple(vec2 p) {
	return texture(surface_noise, p / 32.0 + TIME * vec2(0.021, 0.012)).r
		+ texture(surface_noise, p.yx / 16.0 - TIME * vec2(0.013, 0.031)).g * 0.6
		+ texture(surface_noise, p / 128.0 + TIME * vec2(-0.004, 0.006)).g * 1.6;
}

void vertex() {
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

void fragment() {
	float distance = length(VERTEX);
	// Crests of a real sea are neither straight nor endless.
	vec4 wide = texture(surface_noise, place / 512.0);
	vec2 bend = place + (texture(surface_noise, place / 256.0).rg + wide.gr - 1.0) * 34.0;
	vec3 w = wave(vec2(23.0, 9.0), swell * (0.4 + 1.2 * wide.r), bend) + wave(vec2(-14.0, 31.0), swell * (1.2 - 0.9 * wide.g), bend) + wave(vec2(61.0, 37.0), swell * 0.25, bend);
	float step_size = 0.12 + distance * 0.004;
	float here = ripple(place);
	vec2 s = vec2(ripple(place + vec2(step_size, 0.0)) - here, ripple(place + vec2(0.0, step_size)) - here) / step_size;
	float calm = mix(1.0, 0.25, smoothstep(40.0, 1500.0, distance));
	// Waves smaller than a few pixels only make the sea look rougher.
	float footprint = length(fwidth(place));
	float seen = smoothstep(9.0, 1.5, footprint);
	float seen_small = smoothstep(2.5, 0.3, footprint);
	float gust = 0.55 + 0.9 * texture(surface_noise, place / 512.0).g;
	vec2 slope = w.xy * seen * gust + s * 0.10 * calm * seen_small * gust * (1.0 + rain);
	vec3 up = normalize(vec3(-slope.x, 1.0, -slope.y));
	vec3 n = normalize((VIEW_MATRIX * vec4(up, 0.0)).xyz);

	vec2 bent = SCREEN_UV + n.xy * 0.02 / (1.0 + distance * 0.05);
	float raw = texture(depth_texture, bent).r;
	vec4 behind = INV_PROJECTION_MATRIX * vec4(bent * 2.0 - 1.0, raw, 1.0);
	float water = max(0.0, length(behind.xyz / behind.w) - distance);
	if (water <= 0.0) {
		bent = SCREEN_UV;
	}
	float raw_here = texture(depth_texture, SCREEN_UV).r;
	vec4 bottom = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, raw_here, 1.0);
	bottom = INV_VIEW_MATRIX * vec4(bottom.xyz / bottom.w, 1.0);
	float deepness = clamp((INV_VIEW_MATRIX * vec4(VERTEX, 1.0)).y - bottom.y, 0.0, 50.0);

	vec3 through = exp(-water * vec3(0.55, 0.16, 0.12));
	vec3 below = texture(screen_texture, bent).rgb;
	vec3 body = mix(deep, shallow, exp(-deepness * 0.55));

	// Foam: a moving line of breakers and thin froth at the edge.
	float froth = texture(surface_noise, place / 8.0 + slope * 0.4).b * 0.6 + texture(surface_noise, place / 3.2).a * 0.4;
	float breaker = sin(deepness * 5.5 + TIME * 0.7 + texture(surface_noise, place / 64.0).r * 7.0);
	float foam = smoothstep(0.9, 0.0, deepness) * smoothstep(0.35, 0.95, breaker) * smoothstep(0.40, 0.75, froth);
	foam = max(foam, smoothstep(0.16, 0.02, deepness) * smoothstep(0.3, 0.6, froth));
	foam = max(foam, smoothstep(0.86, 1.0, w.z / (swell * 1.95) * 0.6 + froth * 0.6) * smoothstep(0.52, 0.72, texture(surface_noise, place / 128.0).g) * 0.30 * calm);

	NORMAL = n;
	ALBEDO = mix(body, vec3(0.85), foam);
	EMISSION = below * through * (1.0 - foam) * 0.85;
	ALBEDO *= mix(vec3(1.0) - through * 0.85, vec3(1.0), foam);
	ROUGHNESS = mix(mix(0.05, 0.30, 1.0 - 0.6 * seen_small - 0.4 * seen), 0.8, foam);
	SPECULAR = 0.5;
}
