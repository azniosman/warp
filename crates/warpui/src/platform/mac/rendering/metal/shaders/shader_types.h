#ifndef shader_types_h
#define shader_types_h

#include <simd/simd.h>

typedef struct {
  vector_float2 viewport_size;
} Uniforms;

typedef struct {
  vector_float2 origin;
  vector_float2 size;
  float corner_radius_top_left;
  float corner_radius_top_right;
  float corner_radius_bottom_left;
  float corner_radius_bottom_right;
  float border_top;
  float border_right;
  float border_bottom;
  float border_left;
  vector_float2 background_start;
  vector_float2 background_end;
  vector_float4 background_start_color;
  vector_float4 background_end_color;
  vector_float2 border_start;
  vector_float2 border_end;
  vector_float4 border_start_color;
  vector_float4 border_end_color;
  vector_float4 icon_color;
  int is_icon;
  vector_float2 drop_shadow_offsets;
  vector_float4 drop_shadow_color;
  float drop_shadow_sigma;
  float drop_shadow_padding_factor;
  float dash_length;
  vector_float2 gap_lengths;
} PerRectUniforms;

// Uniforms for the CRT post-processing pass (Gapoterm port, M1 static
// effects). Field order mirrors gapoterm's terminal_static.frag ubuf,
// minus the Qt-supplied qt_Matrix/qt_Opacity. The M3 rasterization
// fields are appended after the original five floats. The virtual
// resolution is two separate floats, NOT a vector_float2: bindgen maps
// vector_float2 to a 4-byte-aligned [f32; 2], so after five floats the
// Rust struct would place a float2 at byte 20 while C/MSL place it at
// byte 24 (8-byte alignment) — the shader then reads garbage and the
// rasterization silently no-ops. Plain floats keep every offset a
// multiple of 4 and identical in C, Rust and MSL. The M3 part 2
// animated-effect fields (time, flickering, static_noise,
// glowing_line) are likewise plain floats (52 bytes total).
typedef struct {
  float screen_curvature;
  float frame_size;
  float rgb_shift;
  float bloom;
  float screen_brightness;
  float virtual_resolution_x;
  float virtual_resolution_y;
  unsigned int rasterization_mode;
  float rasterization_intensity;
  float time;
  float flickering;
  float static_noise;
  float glowing_line;
} PerCrtUniforms;

typedef struct {
  vector_float2 origin;
  vector_float2 size;
  float uv_left;
  float uv_top;
  float uv_width;
  float uv_height;
  float fade_start;
  float fade_end;
  vector_float4 color;
  int is_emoji;
} PerGlyphUniforms;

#endif // shader_types_h
