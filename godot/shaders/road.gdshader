// Pavement with painted lines. UV is metres right of the centre line and metres
// along the road. UV2.x is half the road width; UV2.y is 1 where edge lines stop.
// Vertex alpha is 0 on marked pavement and 1 everywhere else.
shader_type spatial;

uniform float line_width = 0.12;
uniform float edge_inset = 0.25;
uniform float dash_length = 3.0;
uniform float dash_period = 8.0;
uniform vec3 paint : source_color = vec3(0.86, 0.86, 0.82);

// Vertex colours are stored as sRGB.
vec3 linear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}

float hash(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}

// Share of a pixel covered by a band, so thin lines do not flicker far away.
float band(float x, float center, float width, float pixel) {
	float low = max(x - pixel * 0.5, center - width * 0.5);
	float high = min(x + pixel * 0.5, center + width * 0.5);
	return clamp((high - low) / pixel, 0.0, 1.0);
}

void fragment() {
	vec2 pixel = max(fwidth(UV), vec2(0.001));
	float along = mod(UV.y, dash_period);
	float dash = mix(
		band(along, dash_length * 0.5, dash_length, pixel.y),
		dash_length / dash_period,
		smoothstep(0.3, 0.9, pixel.y / dash_period));
	float lines = band(UV.x, 0.0, line_width, pixel.x) * dash;
	float edge = band(abs(UV.x), UV2.x - edge_inset, line_width, pixel.x);
	lines = max(lines, edge * (1.0 - UV2.y));
	lines *= 1.0 - smoothstep(0.0, 0.5, COLOR.a);

	float fade = smoothstep(8.0, 40.0, length(VERTEX));
	float grain = mix(hash(floor(UV * 40.0)), 0.5, fade);
	vec3 surface = linear(COLOR.rgb) * (0.94 + grain * 0.12);
	ALBEDO = mix(surface, paint * (0.9 + grain * 0.1), lines * 0.9);
	ROUGHNESS = 0.9;
	SPECULAR = 0.3;
}
