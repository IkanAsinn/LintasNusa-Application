// Number plate with a printed picture.
shader_type spatial;

uniform sampler2D print : source_color, filter_linear_mipmap_anisotropic, repeat_disable;
// Corner and size of one plate, where the picture holds many.
instance uniform vec4 plate : instance_index(4) = vec4(0.0, 0.0, 1.0, 1.0);

void fragment() {
	ALBEDO = texture(print, plate.xy + UV * plate.zw).rgb;
	ROUGHNESS = 0.45;
	SPECULAR = 0.4;
}
