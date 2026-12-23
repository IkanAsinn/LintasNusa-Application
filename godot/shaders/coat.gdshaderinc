// Paint chosen in the garage. The numbers of `finish` and `pattern` follow the
// lists in crates/game/src/custom.rs.
uniform vec3 paint : source_color = vec3(0.52, 0.055, 0.045);
uniform vec3 accent : source_color = vec3(0.03, 0.03, 0.035);
uniform int finish = 0;
uniform int pattern = 0;
// Patterns are drawn for the size of the Raizan; this brings the car to it.
uniform vec3 pattern_scale = vec3(1.0);
uniform vec3 pattern_move = vec3(0.0);

vec3 hue(float h) {
	vec3 c = clamp(abs(fract(h + vec3(0.0, 0.667, 0.333)) * 6.0 - 3.0) - 1.0, 0.0, 1.0);
	return c * c;
}

float inside(float d) {
	float w = max(fwidth(d), 1e-4);
	return smoothstep(-w, w, d);
}

vec3 painted(vec3 p, vec3 n, sampler2D noise) {
	bool flank = abs(n.x) > 0.62;
	vec3 torn = textureLod(noise, p.zy * 0.55 + p.x * vec2(0.3, 0.1), 0.0).rgb;
	if (pattern == 1) {
		return mix(paint, accent, inside(p.y - 0.462));
	}
	if (pattern == 2) {
		float x = abs(p.x);
		float wide = min(x - 0.055, 0.235 - x);
		float thin = min(x - 0.265, 0.285 - x);
		return mix(paint, accent, flank ? 0.0 : inside(max(wide, thin)));
	}
	if (pattern == 3) {
		float rise = p.y - 0.035 * p.z;
		float wide = min(rise + 0.115, -0.010 - rise);
		float thin = min(rise - 0.012, 0.030 - rise);
		return mix(paint, accent, flank ? inside(max(wide, thin)) : 0.0);
	}
	if (pattern == 4) {
		// Slashes that grow towards the tail.
		float along = p.z + p.y * 1.5 + (torn.r - 0.5) * 0.16;
		float share = clamp((p.z + 1.6) / 3.6, 0.0, 1.0);
		float at = fract(along * 2.6);
		float width = 0.10 + 0.62 * share * share;
		float cut = inside(min(at - 0.02, width - at));
		return mix(paint, accent, cut * step(0.02, share));
	}
	if (pattern == 5) {
		vec2 at = (flank ? p.zy : (abs(n.y) > 0.6 ? p.xz : p.xy)) / 0.135;
		float dark = mod(floor(at.x) + floor(at.y), 2.0);
		vec2 cell = (floor(at) + 0.5);
		float stay = step(textureLod(noise, cell * 0.137, 0.0).g, smoothstep(-1.4, 0.7, p.z) * 0.9 + 0.08);
		return mix(paint, accent, dark * stay);
	}
	if (pattern == 6) {
		vec2 at = (flank ? p.zy : p.zx) * 0.20;
		float a = textureLod(noise, at, 1.0).r;
		float b = textureLod(noise, at * 1.4 + 0.37, 1.0).g;
		vec3 c = mix(paint, accent, inside(a - 0.53));
		c = mix(c, paint * 0.30, inside(b - 0.57));
		return mix(c, mix(paint, vec3(0.42, 0.36, 0.22), 0.7), inside(0.41 - b));
	}
	if (pattern == 7) {
		// Flames from the nose, two rows of tongues.
		float across = flank ? p.y : p.x;
		float bend = 0.045 * sin(p.z * 5.0) + (torn.r - 0.5) * 0.05;
		float tongue = abs(fract((across + bend) / 0.21) - 0.5) * 2.0;
		float uneven = 0.75 + 0.45 * sin(floor((across + bend) / 0.21) * 2.4 + 1.0);
		float reach = -1.45 + 1.75 * pow(1.0 - tongue, 1.4) * uneven;
		float d = reach - p.z;
		vec3 fire = mix(accent, vec3(0.95, 0.06, 0.01), smoothstep(0.75, 0.0, d));
		vec3 c = mix(paint, vec3(0.92, 0.88, 0.80), inside(d + 0.022));
		return mix(c, fire, inside(d));
	}
	if (pattern == 8) {
		// Painted boards of the trucks on the north coast.
		if (flank) {
			float wave = p.y - 0.06 - 0.10 * sin(p.z * 1.9 + 0.6) - 0.05 * p.z;
			float bands = (wave + 0.21) / 0.42;
			float line = min(fract(bands * 6.0), 1.0 - fract(bands * 6.0));
			vec3 c = mix(vec3(0.92), hue(floor(bands * 6.0) / 6.0), inside(line - 0.07));
			return mix(paint, c, inside(min(bands, 1.0 - bands)));
		}
		vec2 sun = vec2(p.x, p.z + 0.95);
		float ray = fract(atan(sun.x, -sun.y) * 16.0 / 6.2832 + 0.25);
		vec3 c = mix(paint, accent, inside(min(ray, 0.5 - ray)));
		float r = length(sun);
		c = mix(c, vec3(0.90, 0.05, 0.02), inside(0.24 - r));
		return mix(c, vec3(0.92), inside(0.022 - abs(r - 0.24)));
	}
	return paint;
}

// Colour, metal, roughness and lacquer. `facing_us` is 1 where the surface
// looks at the camera and 0 at its outline.
void coat(vec3 p, vec3 n, float facing_us, sampler2D noise, out vec3 color, out float metal, out float rough, out float lacquer) {
	color = painted(p * pattern_scale + pattern_move, n, noise);
	float edge = 1.0 - facing_us;
	metal = 0.45;
	rough = 0.34;
	lacquer = 1.0;
	if (finish == 1) {
		metal = 0.0;
		color *= 0.92;
	} else if (finish == 2) {
		metal = 0.15;
		rough = 0.62;
		lacquer = 0.0;
	} else if (finish == 3) {
		metal = 0.35;
		color = mix(color * 1.05, mix(color, accent, 0.35) + vec3(0.10, 0.11, 0.14), smoothstep(0.1, 0.8, edge));
	} else if (finish == 4) {
		metal = 0.75;
		rough = 0.28;
		vec3 other = mix(hue(edge * 0.9 + p.y * 0.12), accent, 0.4);
		color = mix(color, other, smoothstep(0.10, 0.65, edge));
	} else if (finish == 5) {
		metal = 1.0;
		rough = 0.06;
		color = mix(color, vec3(0.9), 0.12);
	} else {
		color *= mix(1.12, 0.62, edge * edge);
	}
}
