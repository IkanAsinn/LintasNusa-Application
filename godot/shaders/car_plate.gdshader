// Number plate with a printed picture.
shader_type spatial;

uniform sampler2D print : source_color, filter_linear_mipmap_anisotropic, repeat_disable;

void fragment() {
	ALBEDO = texture(print, UV).rgb;
	ROUGHNESS = 0.45;
	SPECULAR = 0.4;
}
