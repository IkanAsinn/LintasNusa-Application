// Water on the lens of the camera, or on the visor of a rider: drops that sit,
// drops that run down and leave a trail. Each one bends the picture behind it.
shader_type canvas_item;
render_mode unshaded;

uniform sampler2D screen : hint_screen_texture, filter_linear_mipmap, repeat_disable;
// How much water there is, from 0 to 1.
uniform float wet = 0.0;
// How far the runners have come, in heights of the picture.
uniform float run = 0.0;

vec3 random3(vec2 p) {
	return fract(sin(vec3(dot(p, vec2(12.99, 78.23)), dot(p, vec2(39.35, 11.14)), dot(p, vec2(73.16, 52.24)))) * 43758.5453);
}

float dome(vec2 from, float radius) {
	float d = dot(from, from) / max(radius * radius, 1e-6);
	return sqrt(max(1.0 - d, 0.0)) * radius;
}

// Drops that sit where they fell, and dry or are washed away.
float sitting(vec2 p, float cells, float amount, float pace) {
	vec2 q = p * cells;
	vec2 cell = floor(q);
	vec3 r = random3(cell + cells);
	float life = fract(r.x * 7.31 + TIME * pace * (0.5 + r.y));
	vec2 from = fract(q) - 0.5 - (r.yz - 0.5) * 0.45;
	// No drop is round: gravity pulls it into a pear.
	from.y *= 0.82 + 0.25 * from.y;
	from.x *= 1.0 + 0.30 * (r.z - 0.5) + 0.35 * from.y;
	float radius = (0.10 + 0.20 * r.z * r.z + 0.05 * r.y) * smoothstep(0.0, 0.05, life) * smoothstep(1.0, 0.7, life);
	return step(r.x, amount) * dome(from, radius) / cells;
}

// Drops that run down in fits and starts.
float running(vec2 p, float columns, float amount) {
	float column = floor(p.x * columns);
	vec3 c = random3(vec2(column, columns));
	float down = p.y * 1.5 - run * (0.55 + 0.9 * c.y) + c.z * 9.0;
	vec3 r = random3(vec2(column, floor(down)));
	if (r.x > amount) {
		return 0.0;
	}
	float along = fract(down);
	// The path bends the same way for every drop in this column.
	float middle = 0.5 + (c.x - 0.5) * 0.4 + 0.10 * sin(p.y * 17.0 + c.y * 40.0) + 0.05 * sin(p.y * 41.0 + c.z * 70.0);
	float across = (fract(p.x * columns) - middle) / columns;
	float place = 0.72 + 0.16 * sin(run * 3.0 * (0.6 + r.y) + r.z * 30.0);
	float ahead = (along - place) / 1.5;
	float size = (0.010 + 0.011 * r.z);
	vec2 from = vec2(across * (1.0 - 9.0 * ahead), ahead * (ahead < 0.0 ? 0.62 : 1.0));
	float height = dome(from, size);
	// Beads left behind, smaller the longer the drop is gone.
	if (ahead < 0.0) {
		float left = smoothstep(-0.44, 0.0, ahead);
		vec3 b = random3(vec2(column, floor(p.y * 52.0)));
		vec2 bead = vec2(across + (b.x - 0.5) * 0.006, (fract(p.y * 52.0) - 0.5 + (b.y - 0.5) * 0.4) / 52.0);
		height = max(height, dome(bead, (0.0015 + 0.0052 * b.z) * left));
	}
	return height;
}

float water(vec2 p) {
	// Water holds on to the glass here and there, so outlines are never round.
	p += 0.0042 * sin(p.yx * vec2(47.0, 53.0) + vec2(1.3, 4.1) + 2.0 * sin(p * 19.0));
	p += 0.0016 * sin(p.yx * vec2(131.0, 117.0) + 1.7 * sin(p * 61.0));
	float h = sitting(p, 5.0, wet * 0.26 - 0.03, 0.05);
	h = max(h, sitting(p + 3.7, 12.0, wet * 0.34, 0.07));
	h = max(h, sitting(p + 9.1, 31.0, wet * 0.24, 0.10));
	h = max(h, running(p, 9.0, wet * 0.60 - 0.12));
	return h;
}

void fragment() {
	vec2 shape = vec2(SCREEN_PIXEL_SIZE.y / SCREEN_PIXEL_SIZE.x, 1.0);
	vec2 p = UV * shape;
	float here = water(p);
	if (here <= 0.0) {
		discard;
	}
	float e = SCREEN_PIXEL_SIZE.y * 2.0;
	vec2 slope = vec2(water(p + vec2(e, 0.0)) - here, water(p + vec2(0.0, e)) - here) / e;
	slope = clamp(slope, vec2(-1.6), vec2(1.6));
	// A drop is a strong small lens: it shows a wide view upside down.
	vec2 bent = SCREEN_UV + slope * 0.16 / shape;
	bent = 1.0 - abs(1.0 - abs(bent));
	vec3 seen = textureLod(screen, bent, 2.0).rgb;
	float steep = dot(slope, slope);
	seen *= 1.0 - 0.30 * smoothstep(0.5, 2.6, steep);
	// The sky glints in the upper edge.
	vec3 sky = textureLod(screen, vec2(bent.x, 0.06), 5.0).rgb;
	seen += sky * 0.35 * smoothstep(0.5, 1.3, slope.y) * smoothstep(2.4, 0.9, steep);
	// The lens is not focused on its own glass, so outlines are soft.
	float edge = smoothstep(0.0008, 0.0065, here);
	COLOR = vec4(seen, edge * min(wet * 4.0, 1.0));
}
