#include <MNN/Interpreter.hpp>
#include <MNN/Tensor.hpp>

#include <cstring>
#include <vector>

struct AnheiSession {
    MNN::Interpreter* interpreter;
    MNN::Session* session;
};

extern "C" {

__declspec(dllexport) void* anhei_mnn_load(const char* model_path) {
    if (model_path == nullptr) {
        return nullptr;
    }
    MNN::Interpreter* interpreter = MNN::Interpreter::createFromFile(model_path);
    if (interpreter == nullptr) {
        return nullptr;
    }
    MNN::ScheduleConfig config;
    config.type = MNN_FORWARD_CPU;
    config.numThread = 4;
    MNN::Session* session = interpreter->createSession(config);
    if (session == nullptr) {
        MNN::Interpreter::destroy(interpreter);
        return nullptr;
    }
    return new AnheiSession{interpreter, session};
}

__declspec(dllexport) void* anhei_mnn_load_buffer(const void* data, size_t size) {
    if (data == nullptr || size == 0) {
        return nullptr;
    }
    MNN::Interpreter* interpreter =
        MNN::Interpreter::createFromBuffer(data, static_cast<size_t>(size));
    if (interpreter == nullptr) {
        return nullptr;
    }
    MNN::ScheduleConfig config;
    config.type = MNN_FORWARD_CPU;
    config.numThread = 4;
    MNN::Session* session = interpreter->createSession(config);
    if (session == nullptr) {
        MNN::Interpreter::destroy(interpreter);
        return nullptr;
    }
    return new AnheiSession{interpreter, session};
}
__declspec(dllexport) int anhei_mnn_run(void* handle, const float* input, const int* shape, int dims,
                                        float** output, int* output_count, int* output_shape, int* output_dims) {
    if (handle == nullptr || input == nullptr || shape == nullptr || output == nullptr ||
        output_count == nullptr || output_shape == nullptr || output_dims == nullptr) {
        return -1;
    }
    AnheiSession* state = static_cast<AnheiSession*>(handle);
    MNN::Tensor* input_tensor = state->interpreter->getSessionInput(state->session, nullptr);
    if (input_tensor == nullptr) {
        return -2;
    }
    std::vector<int> dims_vector(shape, shape + dims);
    state->interpreter->resizeTensor(input_tensor, dims_vector);
    state->interpreter->resizeSession(state->session);
    size_t input_count = 1;
    for (int value : dims_vector) {
        input_count *= static_cast<size_t>(value);
    }
    float* input_host = input_tensor->host<float>();
    if (input_host == nullptr) {
        return -3;
    }
    std::memcpy(input_host, input, input_count * sizeof(float));
    if (state->interpreter->runSession(state->session) != MNN::NO_ERROR) {
        return -4;
    }
    MNN::Tensor* output_tensor = state->interpreter->getSessionOutput(state->session, nullptr);
    if (output_tensor == nullptr) {
        return -5;
    }
    MNN::Tensor host_output(output_tensor, output_tensor->getDimensionType());
    output_tensor->copyToHostTensor(&host_output);
    const std::vector<int> shape_out = host_output.shape();
    size_t total = 1;
    for (int value : shape_out) {
        total *= static_cast<size_t>(value);
    }
    if (total == 0 || total > 64 * 1024 * 1024) {
        return -6;
    }
    float* buffer = new float[total];
    std::memcpy(buffer, host_output.host<float>(), total * sizeof(float));
    *output = buffer;
    *output_count = static_cast<int>(total);
    *output_dims = static_cast<int>(shape_out.size());
    for (size_t index = 0; index < shape_out.size() && index < 8; ++index) {
        output_shape[index] = shape_out[index];
    }
    return 0;
}

__declspec(dllexport) void anhei_mnn_free_output(float* buffer) {
    delete[] buffer;
}

__declspec(dllexport) void anhei_mnn_free(void* handle) {
    if (handle == nullptr) {
        return;
    }
    AnheiSession* state = static_cast<AnheiSession*>(handle);
    state->interpreter->releaseSession(state->session);
    MNN::Interpreter::destroy(state->interpreter);
    delete state;
}

}
