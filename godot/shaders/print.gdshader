// Painted boards and cloth banners. One picture holds all prints, 2 columns of
// 16. UV2.x = first print of its kind times 8 plus a shift, over 512;
// UV2.y = how many there are, over 64. Each building picks one of them.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2D prints : source_color, filter_linear_mipmap_anisotropic, repeat_disable;

varying flat vec2 cell;
varying float random;

void vertex() {
	random = INSTANCE_CUSTOM.y;
	int code = int(round(UV2.x * 512.0));
	int count = max(int(round(UV2.y * 64.0)), 1);
	int index = code / 8 + (int(random * 97.0) + code % 8 * 3) % count;
	cell = vec2(float(index / 16), float(index % 16));
}

void fragment() {
	vec2 inside = clamp(UV, vec2(0.004, 0.03), vec2(0.996, 0.97));
	vec2 grid = vec2(2.0, 16.0);
	vec3 albedo = textureGrad(prints, (cell + inside) / grid, dFdx(UV) / grid, dFdy(UV) / grid).rgb;
	// Sun and rain take their share of the colours.
	float grime = texture(surface_noise, UV * vec2(3.0, 0.4) + random).g;
	float pale = 0.25 * fract(random * 6.1);
	albedo = mix(albedo, vec3(dot(albedo, vec3(0.33))) * 0.8 + 0.12, pale);
	albedo *= 0.86 - 0.30 * smoothstep(0.5, 0.9, grime);
	ALBEDO = albedo;
	BACKLIGHT = albedo * 0.25;
	ROUGHNESS = 0.6;
	SPECULAR = 0.3;
	AO = COLOR.a;
	EMISSION = albedo * night * 0.10;
}
