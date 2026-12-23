// Build stub: PveSR registers no input handlers. Only the names the
// CppUserModBase.hpp declarations mention need to exist. See GUI/GUITab.hpp note.
#pragma once
#include <cstdint>
namespace RC
{
    namespace Input
    {
        using Key = unsigned char;
        struct EventCallbackCallable {};
        namespace Handler
        {
            struct ModifierKeyArray {};
        }
    }
}