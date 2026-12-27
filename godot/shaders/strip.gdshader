// Raised pavements and hedges along the roads of a city. UV is metres right of
// the middle and along the piece, on a side metres up and along it. UV2.x: 0
// paving stones, 1 side of a kerb, 2 leaves, 3 rim of a bed; UV2.y the length.
shader_type spatial;

global uniform sampler2D surface_noise : filter_linear_mipmap_anisotropic, repeat_enable;
global uniform float wetness;

varying vec3 place;

void vertex() {
	place = VERTEX;
}

float dice(vec2 p) {
	return fract(sin(dot(mod(p, 1024.0), vec2(12.99, 78.23))) * 43758.5);
}

void fragment() {
	int part = int(UV2.x + 0.5);
	vec3 big = texture(surface_noise, place.xz / 32.0).rgb;
	vec3 small = texture(surface_noise, (place.xz + place.y) / 2.0).rgb;
	float pixel = max(max(fwidth(place.x), fwidth(place.z)), 0.0005);
	float close = smoothstep(0.12, 0.02, pixel);
	vec3 color;
	float roughness = 0.88;
	if (part == 0) {
		// Stones of 20 by 10 cm, in grey with bands of red, and a yellow line
		// with studs for people who cannot see.
		vec2 stone = UV / vec2(0.2, 0.1);
		stone.x += 0.5 * mod(floor(stone.y), 2.0);
		vec2 rim = smoothstep(vec2(0.03), vec2(0.10), abs(fract(stone + 0.5) - 0.5));
		float grain = dice(floor(stone) + floor(place.xz));
		float band = step(0.78, abs(UV.x));
		color = mix(vec3(0.33, 0.33, 0.32), vec3(0.34, 0.17, 0.12), band);
		color *= mix(0.9, (0.80 + 0.32 * grain) * mix(0.55, 1.0, rim.x * rim.y), close);
		float line = smoothstep(0.15 + pixel, 0.15, abs(UV.x));
		vec2 stud = fract(UV / 0.06) - 0.5;
		vec3 yellow = vec3(0.62, 0.44, 0.07) * mix(1.0, 0.8 + 0.4 * smoothstep(0.36, 0.2, length(stud)), smoothstep(0.02, 0.005, pixel));
		color = mix(color, yellow, line * 0.9);
		color *= 0.68 + 0.55 * big.g;
	} else if (part == 1) {
		// Painted black and white, a whole number of times on each piece.
		float pairs = max(round(UV2.y / 1.6), 1.0);
		float along = (UV.y / UV2.y + 0.5) * pairs;
		float w = max(fwidth(along), 0.001);
		float edge = smoothstep(-w, w, 0.25 - abs(fract(along) - 0.5));
		color = mix(vec3(0.62, 0.61, 0.57), vec3(0.055), mix(edge, 0.5, clamp(w * 2.0, 0.0, 1.0)));
		color *= 0.62 + 0.6 * small.g;
	} else if (part == 2) {
		float leaf = texture(surface_noise, vec2(UV.y + place.x * 0.3, UV.x + place.y) / 0.7).r;
		color = mix(vec3(0.030, 0.065, 0.018), vec3(0.11, 0.19, 0.045), smoothstep(0.30, 0.75, leaf * 0.7 + small.r * 0.3));
		// Some bloom.
		float bloom = step(0.80, big.b) * step(0.74, small.b);
		color = mix(color, vec3(0.55, 0.10, 0.16), bloom * close);
		vec2 lean = vec2(leaf - 0.5, small.g - 0.5) * 1.3 * close;
		NORMAL = normalize(NORMAL + vec3(lean, 0.0));
		roughness = 0.75;
	} else {
		color = vec3(0.42, 0.41, 0.38) * (0.65 + 0.5 * small.g);
	}
	float wet = clamp(wetness, 0.0, 1.0);
	ALBEDO = color * (1.0 - 0.3 * wet);
	ROUGHNESS = roughness * (1.0 - 0.45 * wet);
	SPECULAR = 0.35;
}
