project(PvEControlPlane)

set(${PROJECT_NAME}_Sources
        "${CMAKE_CURRENT_SOURCE_DIR}/src/dllmain.cpp"
        )

add_library(${PROJECT_NAME} SHARED ${${PROJECT_NAME}_Sources})
target_link_libraries(${PROJECT_NAME} PRIVATE ImGui)
target_link_libraries(${PROJECT_NAME} PUBLIC UE4SS)