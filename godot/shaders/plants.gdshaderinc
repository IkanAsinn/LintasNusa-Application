// Shared by the near models and the far pictures of plants.
global uniform vec3 eye;
global uniform float tree_distance;
global uniform float wind;
global uniform float wetness;

float noise_at(vec2 pixel) {
	return fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

// 0 where the model is shown, 1 where the picture is.
float farness(vec3 foot) {
	return smoothstep(tree_distance - 7.0, tree_distance, distance(foot.xz, eye.xz));
}

// No two plants have quite the same green; a few are dry.
vec3 leaf_tint(float random) {
	vec3 tint = mix(vec3(0.58, 0.70, 0.55), vec3(0.96, 0.90, 0.78), fract(random * 7.31));
	return tint * mix(0.80, 1.15, fract(random * 23.7));
}
