// Band behind a title: red to gold with a kawung pattern, cut at a slant.
shader_type canvas_item;

uniform vec2 size = vec2(500.0, 70.0);
uniform vec4 from : source_color = vec4(0.74, 0.16, 0.12, 1.0);
uniform vec4 to : source_color = vec4(0.96, 0.62, 0.16, 1.0);
uniform float slant = 0.0;

// Kawung: four oval petals around each crossing, with a dot in the middle.
float kawung(vec2 p) {
	vec2 cell = fract(p) - 0.5;
	vec2 turned = vec2(cell.x + cell.y, cell.x - cell.y) * 0.7071;
	vec2 a = abs(turned);
	vec2 petal = a.x > a.y ? vec2(a.x - 0.34, a.y) : vec2(a.y - 0.34, a.x);
	float shape = length(petal / vec2(0.27, 0.13)) - 1.0;
	float line = 1.0 - smoothstep(0.10, 0.24, abs(shape));
	float seed = 1.0 - smoothstep(0.045, 0.075, length(petal / vec2(1.8, 0.7)));
	float dot_shape = 1.0 - smoothstep(0.03, 0.055, length(cell));
	return max(line, max(seed, dot_shape));
}

void fragment() {
	vec2 p = UV * size;
	vec4 color = mix(from, to, clamp(UV.x + (0.5 - UV.y) * 0.12, 0.0, 1.0));
	// The pattern gathers to the right, away from the words.
	float strength = smoothstep(0.25, 1.0, UV.x) * 0.42;
	color.rgb = mix(color.rgb, vec3(0.30, 0.06, 0.04), kawung(p / 44.0) * strength);
	color.rgb *= 1.0 + 0.14 * (0.5 - UV.y);
	color.a *= clamp(size.x - p.x - (size.y - p.y) * slant * 0.0 - p.y * slant, 0.0, 1.0);
	COLOR = color * vec4(1.0, 1.0, 1.0, COLOR.a);
}
