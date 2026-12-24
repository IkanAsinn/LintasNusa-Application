// Traffic signs: colours in the corners of the mesh, on a film that throws light
// back to where it came from. At night that is the car the player looks from.
shader_type spatial;

#include "surface.gdshaderinc"

global uniform float night;
// Letters of a toll gate, lit from inside.
uniform float lit = 0.0;
// How strongly headlights come back.
uniform float reflective = 1.0;

varying vec3 place;

void vertex() {
	place = VERTEX;
}

void fragment() {
	vec3 albedo = COLOR.rgb;
	float dirt = texture(surface_noise, place.xy / 1.7 + place.z / 2.3).g;
	ALBEDO = albedo * (1.0 - 0.25 * smoothstep(0.5, 0.9, dirt));
	ROUGHNESS = 0.45;
	SPECULAR = 0.35;
	float away = length(VERTEX);
	float facing = max(dot(NORMAL, normalize(-VERTEX)), 0.0);
	float back = reflective * smoothstep(0.35, 0.8, facing) * smoothstep(230.0, 40.0, away) * 0.55;
	EMISSION = albedo * night * (lit * 2.2 + back * (1.0 - lit));
}
