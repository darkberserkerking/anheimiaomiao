#include <cstdio>
#include <cstdlib>
#include <vector>

extern "C" {
void* anhei_mnn_load(const char* model_path);
int anhei_mnn_run(void* handle, const float* input, const int* shape, int dims, float** output,
                  int* output_count, int* output_shape, int* output_dims);
void anhei_mnn_free_output(float* buffer);
void anhei_mnn_free(void* handle);
}

int main(int argc, char** argv) {
    if (argc < 3) {
        std::printf("usage: test <model.mnn> <dim0> [dim1 ...]\n");
        return 2;
    }
    std::vector<int> shape;
    for (int index = 2; index < argc; ++index) {
        shape.push_back(std::atoi(argv[index]));
    }
    size_t count = 1;
    for (int value : shape) {
        count *= static_cast<size_t>(value);
    }
    std::printf("loading %s shape=[", argv[1]);
    for (size_t index = 0; index < shape.size(); ++index) {
        std::printf("%d%s", shape[index], index + 1 < shape.size() ? "," : "");
    }
    std::printf("]\n");
    void* handle = anhei_mnn_load(argv[1]);
    if (handle == nullptr) {
        std::printf("load failed\n");
        return 1;
    }
    std::vector<float> input(count, 0.0f);
    float* output = nullptr;
    int out_count = 0;
    int out_shape[8] = {0};
    int out_dims = 0;
    int code = anhei_mnn_run(handle, input.data(), shape.data(), static_cast<int>(shape.size()),
                             &output, &out_count, out_shape, &out_dims);
    std::printf("run code=%d dims=%d count=%d shape=[", code, out_dims, out_count);
    for (int index = 0; index < out_dims && index < 8; ++index) {
        std::printf("%d%s", out_shape[index], index + 1 < out_dims ? "," : "");
    }
    std::printf("]\n");
    if (output != nullptr) {
        anhei_mnn_free_output(output);
    }
    anhei_mnn_free(handle);
    return code == 0 ? 0 : 1;
}
