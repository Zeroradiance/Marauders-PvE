// Build stub: PveSR has no GUI tabs; the real GUITab.hpp drags the ImGui console
// (TextEditor.h) and MSVC-only STL code that libc++ rejects. CppUserModBase.hpp
// only needs the type (and its RenderFunctionType member typedef) to exist for
// its GUITabs member and the register_tab declaration.
#pragma once
#include <memory>
namespace RC
{
    class CppUserModBase;
    namespace GUI
    {
        class GUITab
        {
        public:
            // must match the shipped UE4SS.dll register_tab export (takes the mod ptr)
            using RenderFunctionType = void (*)(CppUserModBase*);
        };
    }
}