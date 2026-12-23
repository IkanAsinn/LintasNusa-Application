// Flat sea with moving ripples. The waves repeat within 512 m, the step in
// which the floating origin moves, so a shift does not show.
shader_type spatial;

uniform vec3 deep : source_color = vec3(0.02, 0.13, 0.19);
uniform float height = 0.035;

varying vec2 place;

const float UNIT_WAVE = 6.28318530718 / 512.0;

vec2 slope(vec2 waves, float speed, vec2 p, float amount) {
	vec2 k = waves * UNIT_WAVE;
	return k * cos(dot(k, p) + TIME * speed) * amount;
}

void vertex() {
	place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

void fragment() {
	float near = 1.0 - smoothstep(60.0, 900.0, length(VERTEX));
	vec2 s = slope(vec2(37.0, 12.0), 1.1, place, height * 2.0);
	s += slope(vec2(-21.0, 71.0), 1.7, place, height);
	s += slope(vec2(133.0, -58.0), 2.4, place, height * 0.6);
	s += slope(vec2(-97.0, -181.0), 2.9, place, height * 0.4);
	vec3 up = normalize(vec3(-s.x * near, 1.0, -s.y * near));
	NORMAL = normalize((VIEW_MATRIX * vec4(up, 0.0)).xyz);
	ALBEDO = deep;
	ROUGHNESS = 0.12;
	SPECULAR = 0.5;
}
