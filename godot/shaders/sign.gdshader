// Printed panels, lit from inside at night.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
uniform sampler2D print : source_color, filter_linear_mipmap_anisotropic, repeat_disable;

void fragment() {
	vec3 albedo = texture(print, UV).rgb;
	float grime = texture(surface_noise, UV * 3.0).r;
	ALBEDO = albedo * (0.80 + 0.12 * grime);
	ROUGHNESS = 0.35;
	SPECULAR = 0.4;
	EMISSION = albedo * night * 0.9;
}
