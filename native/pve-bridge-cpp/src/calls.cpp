// Find an object by path and call one of its reflected functions, marshalling PveValue into the parameter buffer.
#include "calls.hpp"

#include <set>
#include <vector>
#include <windows.h>

#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/FProperty.hpp>
#include <Unreal/FString.hpp>
#include <Unreal/Property/FBoolProperty.hpp>
#include <Unreal/Property/FObjectProperty.hpp>
#include <Unreal/Property/FStrProperty.hpp>
#include <Unreal/Property/NumericPropertyTypes.hpp>
#include <Unreal/UFunction.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UObjectGlobals.hpp>

using namespace RC;
using namespace RC::Unreal;

namespace pve
{
    std::wstring widen(PveStr text)
    {
        if (!text.ptr || !text.len) return {};
        const int n = MultiByteToWideChar(CP_UTF8, 0, text.ptr, static_cast<int>(text.len), nullptr, 0);
        std::wstring out(n, L'\0');
        MultiByteToWideChar(CP_UTF8, 0, text.ptr, static_cast<int>(text.len), out.data(), n);
        return out;
    }

    void log_line(const std::wstring& line)
    {
        Output::send<LogLevel::Default>(STR("[PvEMod] {}\n"), line);
    }

    PveObj find_object(PveStr path)
    {
        const std::wstring name = widen(path);
        return reinterpret_cast<PveObj>(UObjectGlobals::StaticFindObject<UObject*>(nullptr, nullptr, name.c_str()));
    }

    // the function's real parameter list, once per function, so a wrong call can be put right from the log
    static void log_parameters(UFunction* fn)
    {
        static std::set<UFunction*> logged;
        if (!logged.insert(fn).second) return;
        std::wstring line = fn->GetFullName() + L" takes:";
        for (FProperty* p : fn->ForEachProperty())
        {
            if (!p->HasAnyPropertyFlags(CPF_Parm)) continue;
            line += L" " + p->GetClass().GetName() + L" " + p->GetName();
            if (p->HasAnyPropertyFlags(CPF_ReturnParm)) line += L" (return)";
            line += L";";
        }
        log_line(line);
    }

    static bool fill(FProperty* p, uint8_t* buffer, const PveValue& value)
    {
        void* at = p->ContainerPtrToValuePtr<void>(buffer);
        if (CastField<FObjectProperty>(p) && (value.kind == PVE_OBJ || value.kind == PVE_NONE))
        {
            *static_cast<UObject**>(at) = value.kind == PVE_OBJ ? reinterpret_cast<UObject*>(value.v.obj) : nullptr;
        }
        else if (auto* b = CastField<FBoolProperty>(p); b && value.kind == PVE_BOOL)
        {
            b->SetPropertyValue(at, value.v.i != 0);
        }
        else if (CastField<FIntProperty>(p) && value.kind == PVE_INT)
        {
            *static_cast<int32_t*>(at) = static_cast<int32_t>(value.v.i);
        }
        else if (CastField<FFloatProperty>(p) && value.kind == PVE_FLOAT)
        {
            *static_cast<float*>(at) = static_cast<float>(value.v.f);
        }
        else if (CastField<FStrProperty>(p) && value.kind == PVE_STR)
        {
            *static_cast<FString*>(at) = FString(widen(value.v.str).c_str());
        }
        else
        {
            return false;
        }
        return true;
    }

    static int32_t read(FProperty* p, uint8_t* buffer, PveValue* ret)
    {
        void* at = p->ContainerPtrToValuePtr<void>(buffer);
        if (CastField<FObjectProperty>(p))
        {
            ret->kind = PVE_OBJ;
            ret->v.obj = reinterpret_cast<PveObj>(*static_cast<UObject**>(at));
        }
        else if (auto* b = CastField<FBoolProperty>(p))
        {
            ret->kind = PVE_BOOL;
            ret->v.i = b->GetPropertyValue(at) ? 1 : 0;
        }
        else if (CastField<FIntProperty>(p))
        {
            ret->kind = PVE_INT;
            ret->v.i = *static_cast<int32_t*>(at);
        }
        else if (CastField<FFloatProperty>(p))
        {
            ret->kind = PVE_FLOAT;
            ret->v.f = *static_cast<float*>(at);
        }
        else
        {
            return PVE_RET_TYPE; // strings and structs are not returned yet
        }
        return PVE_OK;
    }

    int32_t call(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret)
    {
        ret->kind = PVE_NONE;
        auto* object = reinterpret_cast<UObject*>(self);
        if (!object) return PVE_NO_OBJECT;
        UFunction* fn = object->GetFunctionByNameInChain(widen(function).c_str());
        if (!fn) return PVE_NO_FUNCTION;

        std::vector<FProperty*> inputs, all;
        FProperty* result = nullptr;
        for (FProperty* p : fn->ForEachProperty())
        {
            if (!p->HasAnyPropertyFlags(CPF_Parm)) continue;
            all.push_back(p);
            if (p->HasAnyPropertyFlags(CPF_ReturnParm)) result = p;
            else inputs.push_back(p);
        }
        if (inputs.size() != n)
        {
            log_parameters(fn);
            return PVE_ARG_COUNT;
        }

        // UE's buffers are at most 16-byte aligned
        std::vector<std::max_align_t> storage(fn->GetPropertiesSize() / sizeof(std::max_align_t) + 2);
        auto* buffer = reinterpret_cast<uint8_t*>(storage.data());
        int32_t status = PVE_OK;
        for (size_t i = 0; i < n && status == PVE_OK; ++i)
        {
            if (!fill(inputs[i], buffer, args[i])) status = PVE_ARG_TYPE;
        }
        if (status == PVE_OK)
        {
            object->ProcessEvent(fn, buffer);
            if (result) status = read(result, buffer, ret);
        }
        else
        {
            log_parameters(fn);
        }
        for (FProperty* p : all) p->DestroyValue_InContainer(buffer);
        return status;
    }
}
