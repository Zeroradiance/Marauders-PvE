#include "dump.hpp"
#include "calls.hpp"

#include <cstdio>
#include <filesystem>
#include <format>
#include <fstream>
#include <vector>
#include <windows.h>
#include <bcrypt.h>

#include <Unreal/UFunction.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UObjectGlobals.hpp>

using namespace RC;
using namespace RC::Unreal;

namespace pve
{
    static std::string utf8(const std::wstring& text)
    {
        const int n = WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr);
        std::string out(n, '\0');
        WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), out.data(), n, nullptr, nullptr);
        return out;
    }

    // the file's SHA-256 as hex, or empty
    static std::string sha256(const std::wstring& path)
    {
        std::ifstream file{std::filesystem::path(path), std::ios::binary};
        if (!file) return {};
        BCRYPT_ALG_HANDLE algorithm{};
        BCRYPT_HASH_HANDLE hash{};
        std::string out;
        if (BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, nullptr, 0) != 0) return out;
        if (BCryptCreateHash(algorithm, &hash, nullptr, 0, nullptr, 0, 0) == 0)
        {
            std::vector<char> block(1 << 20);
            bool ok = true;
            while (ok && (file.read(block.data(), block.size()) || file.gcount() > 0))
            {
                ok = BCryptHashData(hash, reinterpret_cast<PUCHAR>(block.data()), static_cast<ULONG>(file.gcount()), 0) == 0;
            }
            unsigned char digest[32];
            if (ok && BCryptFinishHash(hash, digest, sizeof(digest), 0) == 0)
            {
                for (unsigned char byte : digest) out += std::format("{:02x}", byte);
            }
            BCryptDestroyHash(hash);
        }
        BCryptCloseAlgorithmProvider(algorithm, 0);
        return out;
    }

    void dump_functions_if_asked(const std::wstring& dll_dir)
    {
        std::ifstream project_file{std::filesystem::path(dll_dir + L"\\pveproject.txt")};
        std::string root;
        if (!std::getline(project_file, root) || root.empty()) return;
        const std::filesystem::path bridge = std::filesystem::path(reinterpret_cast<const char8_t*>(root.c_str())) / L"bridge";
        // deleting it is the check: asked once, written once
        if (!DeleteFileW((bridge / L"dump_functions.txt").c_str())) return;

        std::wstring exe(32768, L'\0');
        exe.resize(GetModuleFileNameW(nullptr, exe.data(), static_cast<DWORD>(exe.size())));
        const auto base = reinterpret_cast<uintptr_t>(GetModuleHandleW(nullptr));
        const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(base);
        const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(base + dos->e_lfanew);
        const uintptr_t size = nt->OptionalHeader.SizeOfImage;

        std::ofstream out{bridge / L"functions.tsv", std::ios::binary | std::ios::trunc};
        out << "sha256\t" << sha256(exe) << "\n";
        size_t written = 0;
        UObjectGlobals::ForEachUObject([&](UObject* object, int32, int32) {
            if (object && object->IsA<UFunction>())
            {
                auto* function = static_cast<UFunction*>(object);
                const auto address = reinterpret_cast<uintptr_t>(function->GetFuncPtr());
                // script functions share the engine's interpreter; only native ones have code of their own
                if (function->HasAnyFunctionFlags(FUNC_Native) && address >= base && address - base < size)
                {
                    std::wstring name = function->GetFullName();
                    name.erase(0, name.find(L' ') + 1);
                    out << utf8(name) << '\t' << std::format("{:x}", address - base) << '\n';
                    ++written;
                }
            }
            return LoopAction::Continue;
        });
        log_line(std::format(L"wrote {} native functions to bridge/functions.tsv", written));
    }
}
