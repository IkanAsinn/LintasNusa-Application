// Looks of towers, shared by their walls and by what stands out from those.
// Kinds: 0 glass, 1 office of concrete, 2 flats, 3 hotel, 4 shops, 5 works.

float dice(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}

vec3 wall_paint(int kind, float r) {
	float pick = fract(r * 5.7);
	if (kind == 1) {
		vec3 c[4] = vec3[](vec3(0.46, 0.44, 0.40), vec3(0.30, 0.31, 0.32), vec3(0.55, 0.52, 0.46), vec3(0.36, 0.27, 0.22));
		return c[int(pick * 3.99)];
	}
	if (kind == 2) {
		vec3 c[5] = vec3[](vec3(0.66, 0.63, 0.57), vec3(0.60, 0.50, 0.38), vec3(0.52, 0.55, 0.56), vec3(0.68, 0.60, 0.50), vec3(0.42, 0.40, 0.38));
		return c[int(pick * 4.99)];
	}
	if (kind == 3) {
		vec3 c[4] = vec3[](vec3(0.60, 0.54, 0.44), vec3(0.64, 0.62, 0.58), vec3(0.34, 0.26, 0.20), vec3(0.50, 0.42, 0.33));
		return c[int(pick * 3.99)];
	}
	if (kind == 4) {
		vec3 c[6] = vec3[](vec3(0.72, 0.70, 0.66), vec3(0.62, 0.55, 0.44), vec3(0.56, 0.57, 0.58), vec3(0.60, 0.36, 0.26), vec3(0.42, 0.50, 0.54), vec3(0.70, 0.62, 0.42));
		return c[int(pick * 5.99)];
	}
	if (kind == 5) {
		vec3 c[5] = vec3[](vec3(0.58, 0.60, 0.61), vec3(0.42, 0.52, 0.60), vec3(0.66, 0.65, 0.60), vec3(0.46, 0.56, 0.48), vec3(0.62, 0.52, 0.42));
		return c[int(pick * 4.99)];
	}
	return mix(vec3(0.16, 0.17, 0.18), vec3(0.42, 0.44, 0.46), pick);
}
