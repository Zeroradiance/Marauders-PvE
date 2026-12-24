// Find an object by path and call one of its reflected functions, marshalling PveValue into the parameter buffer.
#include "calls.hpp"

#include <cstring>
#include <set>
#include <unordered_map>
#include <vector>
#include <windows.h>

#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/FProperty.hpp>
#include <Unreal/FString.hpp>
#include <Unreal/FText.hpp>
#include <Unreal/FWeakObjectPtr.hpp>
#include <Unreal/Property/FBoolProperty.hpp>
#include <Unreal/Property/FEnumProperty.hpp>
#include <Unreal/Property/FObjectProperty.hpp>
#include <Unreal/Property/FStrProperty.hpp>
#include <Unreal/Property/FStructProperty.hpp>
#include <Unreal/Property/FTextProperty.hpp>
#include <Unreal/Property/NumericPropertyTypes.hpp>
#include <Unreal/UFunction.hpp>
#include <Unreal/UClass.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UScriptStruct.hpp>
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

    std::string narrow(const std::wstring& text)
    {
        const int n = WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr);
        std::string out(n, '\0');
        WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), out.data(), n, nullptr, nullptr);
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

    struct Found
    {
        FProperty* property{};
        void* at{};
    };

    // "Slot.Padding.Left": each step but the last goes into a struct, or into the object a property points at
    static int32_t find_property(PveObj self, const std::wstring& path, Found& found)
    {
        auto* object = reinterpret_cast<UObject*>(self);
        if (!object) return PVE_NO_OBJECT;
        UStruct* type = object->GetClassPrivate();
        auto* container = reinterpret_cast<uint8_t*>(object);
        for (size_t start = 0;;)
        {
            const size_t dot = path.find(L'.', start);
            const std::wstring part = path.substr(start, dot - start);
            FProperty* property = nullptr;
            for (FProperty* p : type->ForEachPropertyInChain())
            {
                if (p->GetName() == part)
                {
                    property = p;
                    break;
                }
            }
            if (!property) return PVE_NO_FUNCTION;
            void* at = property->ContainerPtrToValuePtr<void>(container);
            if (dot == std::wstring::npos)
            {
                found = {property, at};
                return PVE_OK;
            }
            if (auto* s = CastField<FStructProperty>(property))
            {
                type = s->GetStruct();
                container = static_cast<uint8_t*>(at);
            }
            else if (CastField<FObjectProperty>(property))
            {
                UObject* next = *static_cast<UObject**>(at);
                if (!next) return PVE_NO_OBJECT;
                type = next->GetClassPrivate();
                container = reinterpret_cast<uint8_t*>(next);
            }
            else
            {
                return PVE_ARG_TYPE;
            }
            start = dot + 1;
        }
    }

    // byte and enum properties: one byte, or four
    static void write_int(FProperty* p, void* at, int64_t value)
    {
        if (p->GetElementSize() == 1) *static_cast<uint8_t*>(at) = static_cast<uint8_t>(value);
        else *static_cast<int32_t*>(at) = static_cast<int32_t>(value);
    }

    static bool fill_at(FProperty* p, void* at, const PveValue& value)
    {
        if (value.kind == PVE_PROP)
        {
            Found from;
            if (find_property(value.v.prop->obj, widen(value.v.prop->path), from) != PVE_OK) return false;
            if (p->GetElementSize() != from.property->GetElementSize()) return false;
            auto* to_struct = CastField<FStructProperty>(p);
            auto* from_struct = CastField<FStructProperty>(from.property);
            if (to_struct || from_struct)
            {
                if (!to_struct || !from_struct || to_struct->GetStruct() != from_struct->GetStruct()) return false;
            }
            else if (p->GetClass().GetName() != from.property->GetClass().GetName())
            {
                return false;
            }
            p->CopyCompleteValue(at, from.at);
            return true;
        }
        if (CastField<FObjectProperty>(p) && (value.kind == PVE_OBJ || value.kind == PVE_NONE))
        {
            *static_cast<UObject**>(at) = value.kind == PVE_OBJ ? reinterpret_cast<UObject*>(value.v.obj) : nullptr;
        }
        else if (auto* b = CastField<FBoolProperty>(p); b && value.kind == PVE_BOOL)
        {
            b->SetPropertyValue(at, value.v.i != 0);
        }
        else if ((CastField<FByteProperty>(p) || CastField<FEnumProperty>(p)) && value.kind == PVE_INT)
        {
            write_int(p, at, value.v.i);
        }
        else if (CastField<FTextProperty>(p) && value.kind == PVE_STR)
        {
            *static_cast<FText*>(at) = FText(widen(value.v.str).c_str());
        }
        else if (CastField<FStructProperty>(p) && value.kind == PVE_VEC2 && p->GetElementSize() == 8)
        {
            std::memcpy(at, &value.v.i, 8);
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

    static bool fill(FProperty* p, uint8_t* buffer, const PveValue& value)
    {
        return fill_at(p, p->ContainerPtrToValuePtr<void>(buffer), value);
    }

    // a returned string lives here until the next one
    static void give_string(const std::wstring& text, PveValue* ret)
    {
        static thread_local std::string kept;
        kept = narrow(text);
        ret->kind = PVE_STR;
        ret->v.str = PveStr{kept.data(), kept.size()};
    }

    static int32_t read_at(FProperty* p, void* at, PveValue* ret)
    {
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
        else if (CastField<FByteProperty>(p) || CastField<FEnumProperty>(p))
        {
            ret->kind = PVE_INT;
            ret->v.i = p->GetElementSize() == 1 ? *static_cast<uint8_t*>(at) : *static_cast<int32_t*>(at);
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
        else if (CastField<FTextProperty>(p))
        {
            give_string(static_cast<FText*>(at)->ToString(), ret);
        }
        else
        {
            return PVE_RET_TYPE; // other types are not returned yet
        }
        return PVE_OK;
    }

    int32_t get(PveObj self, PveStr path, PveValue* ret)
    {
        ret->kind = PVE_NONE;
        Found found;
        const int32_t status = find_property(self, widen(path), found);
        return status == PVE_OK ? read_at(found.property, found.at, ret) : status;
    }

    int32_t set(PveObj self, PveStr name, const PveValue* value)
    {
        Found found;
        const int32_t status = find_property(self, widen(name), found);
        if (status != PVE_OK) return status;
        return fill_at(found.property, found.at, *value) ? PVE_OK : PVE_ARG_TYPE;
    }

    int32_t name(PveObj self, PveValue* ret)
    {
        ret->kind = PVE_NONE;
        auto* object = reinterpret_cast<UObject*>(self);
        if (!object) return PVE_NO_OBJECT;
        give_string(object->GetName(), ret);
        return PVE_OK;
    }

    // handles are never reused, so an old one cannot resolve to a newer object
    static std::unordered_map<uint64_t, FWeakObjectPtr> handles;
    static uint64_t last_handle = 0;

    uint64_t keep(PveObj self)
    {
        auto* object = reinterpret_cast<UObject*>(self);
        if (!object) return 0;
        handles[++last_handle] = object;
        return last_handle;
    }

    PveObj resolve(uint64_t handle)
    {
        const auto found = handles.find(handle);
        if (found == handles.end()) return 0;
        UObject* object = found->second.Get();
        if (!object) handles.erase(found);
        return reinterpret_cast<PveObj>(object);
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
            if (result) status = read_at(result, result->ContainerPtrToValuePtr<void>(buffer), ret);
        }
        else
        {
            log_parameters(fn);
        }
        for (FProperty* p : all) p->DestroyValue_InContainer(buffer);
        return status;
    }
}
