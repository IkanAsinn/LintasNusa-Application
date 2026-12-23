// Shared by the car's paint and glass. The mask holds distances to painted
// outlines, 8 cm across its range: r = glass, g = black trim, b = distance to
// the nearest shut line (4 cm), a = wheel arches.
global uniform float wetness;
global uniform float rain;
global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;

uniform sampler2D mask : filter_linear, repeat_disable;

varying vec3 place;
varying vec3 facing;

// The mask shows the car from the side, front, back and top.
vec4 read_mask() {
	vec3 n = normalize(facing);
	float x = abs(place.x);
	vec2 uv;
	if (abs(n.x) > 0.62) {
		uv = vec2(place.z + 2.4, 1.3 - place.y) / 4.8;
	} else if (n.z < -0.72) {
		uv = vec2(x, 1.3 - place.y + 1.8) / 4.8;
	} else if (n.z > 0.72) {
		uv = vec2(x + 1.0008, 1.3 - place.y + 1.8) / 4.8;
	} else {
		uv = vec2(place.z + 2.4, 1.0 - x + 3.6) / 4.8;
	}
	return textureLod(mask, uv, 0.0);
}

float metres(float value) {
	return (value - 0.5) * 0.08;
}
