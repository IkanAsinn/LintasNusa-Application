// Shared by the car's paint and glass. The mask holds distances to painted
// outlines, 8 cm across its range: r = glass, g = black trim, b = distance to
// the nearest shut line (4 cm), a = wheel arches.
global uniform float wetness;
global uniform float rain;
global uniform sampler2D surface_noise : filter_linear_mipmap, repeat_enable;

uniform sampler2D mask : filter_linear, repeat_disable;
// The car on the mask: start along z, height of the top, and size, in metres.
uniform vec3 sheet = vec3(-2.4, 1.3, 4.8);
// Height of the lower edge of the windows, and of the road.
uniform float belt = 0.45;
uniform float ground = -0.68;

varying vec3 place;
varying vec3 facing;

// The mask shows the car from the side, front, back and top.
vec4 read_mask() {
	vec3 n = normalize(facing);
	float x = abs(place.x);
	vec2 uv;
	if (abs(n.x) > 0.62) {
		uv = vec2(place.z - sheet.x, sheet.y - place.y);
	} else if (n.z < -0.72) {
		uv = vec2(x, sheet.y - place.y + 0.375 * sheet.z);
	} else if (n.z > 0.72) {
		uv = vec2(x + 0.208496 * sheet.z, sheet.y - place.y + 0.375 * sheet.z);
	} else {
		uv = vec2(place.z - sheet.x, 0.958333 * sheet.z - x);
	}
	uv /= sheet.z;
	return textureLod(mask, uv, 0.0);
}

float metres(float value) {
	return (value - 0.5) * 0.08;
}
