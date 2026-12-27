// Printed panels of the ferry and the terminal. COLOR.r = how brightly a panel is
// lit from inside, UV2.x = root of the baked light, COLOR.a = sky seen.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2D print : source_color, filter_linear_mipmap_anisotropic, repeat_disable;

varying vec3 place;

void vertex() {
	place = VERTEX;
}

void fragment() {
	vec3 albedo = texture(print, UV).rgb;
	float grime = texture(surface_noise, place.xy / 1.9 + place.z / 2.3).g;
	albedo *= 0.96 - 0.34 * smoothstep(0.45, 0.9, grime) * (1.0 - COLOR.r);
	ALBEDO = albedo * 0.85;
	ROUGHNESS = 0.42;
	SPECULAR = 0.4 * smoothstep(0.02, 0.35, COLOR.a);
	AO = COLOR.a;
	float baked = UV2.x * UV2.x * mix(0.6, 1.0, night);
	EMISSION = albedo * (vec3(1.0, 0.93, 0.80) * baked + COLOR.r * mix(0.5, 1.3, night));
}
