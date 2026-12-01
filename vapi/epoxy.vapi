/* epoxy.vapi — OpenGL 3.3 Core / ES 3.0 bindings via libepoxy */

[CCode (cheader_filename = "epoxy/gl.h", cprefix = "GL_")]
namespace GL {
    /* Clear & state constants */
    public const uint COLOR_BUFFER_BIT;
    public const uint DEPTH_BUFFER_BIT;
    public const uint DEPTH_TEST;
    public const uint LESS;
    public const uint CULL_FACE;
    public const uint BACK;
    public const uint BLEND;
    public const uint SRC_ALPHA;
    public const uint ONE_MINUS_SRC_ALPHA;

    /* Primitive & type constants */
    public const uint LINES;
    public const uint TRIANGLES;
    public const uint FLOAT;
    public const bool FALSE;
    public const bool TRUE;

    /* Buffer constants */
    public const uint ARRAY_BUFFER;
    public const uint STATIC_DRAW;
    public const uint DYNAMIC_DRAW;

    /* Shader & program constants */
    public const uint VERTEX_SHADER;
    public const uint FRAGMENT_SHADER;
    public const uint COMPILE_STATUS;
    public const uint LINK_STATUS;
    public const uint INFO_LOG_LENGTH;

    /* State & clearing */
    [CCode (cname = "glClearColor")]
    public void clear_color (float red, float green, float blue, float alpha);

    [CCode (cname = "glClear")]
    public void clear (uint mask);

    [CCode (cname = "glEnable")]
    public void enable (uint cap);

    [CCode (cname = "glDisable")]
    public void disable (uint cap);

    [CCode (cname = "glDepthFunc")]
    public void depth_func (uint func);

    [CCode (cname = "glCullFace")]
    public void cull_face (uint mode);

    [CCode (cname = "glViewport")]
    public void viewport (int x, int y, int width, int height);

    [CCode (cname = "glBlendFunc")]
    public void blend_func (uint sfactor, uint dfactor);

    [CCode (cname = "glLineWidth")]
    public void line_width (float width);

    /* Vertex Array Objects */
    [CCode (cname = "glGenVertexArrays")]
    public void gen_vertex_arrays (int n, [CCode (array_length = false)] uint[] arrays);

    [CCode (cname = "glDeleteVertexArrays")]
    public void delete_vertex_arrays (int n, [CCode (array_length = false)] uint[] arrays);

    [CCode (cname = "glBindVertexArray")]
    public void bind_vertex_array (uint array);

    /* Vertex Buffer Objects */
    [CCode (cname = "glGenBuffers")]
    public void gen_buffers (int n, [CCode (array_length = false)] uint[] buffers);

    [CCode (cname = "glDeleteBuffers")]
    public void delete_buffers (int n, [CCode (array_length = false)] uint[] buffers);

    [CCode (cname = "glBindBuffer")]
    public void bind_buffer (uint target, uint buffer);

    [CCode (cname = "glBufferData")]
    public void buffer_data (uint target, ssize_t size, void* data, uint usage);

    /* Vertex attributes */
    [CCode (cname = "glEnableVertexAttribArray")]
    public void enable_vertex_attrib_array (uint index);

    [CCode (cname = "glVertexAttribPointer")]
    public void vertex_attrib_pointer (uint index, int size, uint type, bool normalized, int stride, void* pointer);

    /* Shaders */
    [CCode (cname = "glCreateShader")]
    public uint create_shader (uint type);

    [CCode (cname = "glDeleteShader")]
    public void delete_shader (uint shader);

    [CCode (cname = "glShaderSource")]
    public void shader_source (uint shader, int count, [CCode (array_length = false, type = "const GLchar * const *")] string[] str, [CCode (array_length = false)] int[]? length);

    [CCode (cname = "glCompileShader")]
    public void compile_shader (uint shader);

    [CCode (cname = "glGetShaderiv")]
    public void get_shaderiv (uint shader, uint pname, out int @params);

    [CCode (cname = "glGetShaderInfoLog")]
    public void get_shader_info_log (uint shader, int buf_size, out int length, [CCode (array_length = false)] char[] info_log);

    /* Programs */
    [CCode (cname = "glCreateProgram")]
    public uint create_program ();

    [CCode (cname = "glDeleteProgram")]
    public void delete_program (uint program);

    [CCode (cname = "glAttachShader")]
    public void attach_shader (uint program, uint shader);

    [CCode (cname = "glLinkProgram")]
    public void link_program (uint program);

    [CCode (cname = "glGetProgramiv")]
    public void get_programiv (uint program, uint pname, out int @params);

    [CCode (cname = "glGetProgramInfoLog")]
    public void get_program_info_log (uint program, int buf_size, out int length, [CCode (array_length = false)] char[] info_log);

    [CCode (cname = "glUseProgram")]
    public void use_program (uint program);

    /* Uniforms & drawing */
    [CCode (cname = "glGetUniformLocation")]
    public int get_uniform_location (uint program, string name);

    [CCode (cname = "glUniformMatrix4fv")]
    public void uniform_matrix_4fv (int location, int count, bool transpose, [CCode (array_length = false)] float[] value);

    [CCode (cname = "glUniform3f")]
    public void uniform_3f (int location, float v0, float v1, float v2);

    [CCode (cname = "glDrawArrays")]
    public void draw_arrays (uint mode, int first, int count);
}
