
/* WARNING: Function: __security_check_cookie replaced with injection: security_check_cookie */

void FUN_140a44650(longlong *param_1,longlong param_2,undefined1 param_3)

{
  longlong lVar1;
  undefined8 uVar2;
  undefined1 auStack_1b8 [32];
  longlong local_198 [4];
  undefined1 local_178;
  undefined4 local_174;
  undefined1 local_170;
  undefined1 local_16f;
  longlong local_168 [4];
  longlong local_148;
  undefined4 local_140;
  undefined4 local_13c;
  undefined4 local_138;
  undefined4 local_134;
  longlong local_128;
  undefined4 local_120;
  undefined1 local_118;
  longlong local_110 [10];
  longlong local_c0;
  undefined8 local_b8;
  undefined8 uStack_b0;
  longlong local_a0;
  undefined4 local_98;
  longlong local_90 [4];
  longlong local_70;
  undefined8 local_68;
  undefined8 uStack_60;
  longlong local_50;
  undefined4 local_48;
  undefined1 local_40;
  ulonglong local_38;
  
  local_38 = DAT_1457d2080 ^ (ulonglong)auStack_1b8;
  local_198[0] = 0;
  local_198[1] = 0;
  local_198[2] = 0;
  local_198[3] = 0;
  local_168[0] = 0;
  local_168[1] = 0;
  local_148 = 0;
  local_140 = 0;
  local_134 = 0;
  local_128 = 0;
  local_120 = 0;
  local_110[0] = 0;
  local_110[1] = 0;
  local_110[2] = 0;
  local_110[3] = 0;
  local_110[4] = 0;
  local_110[5] = 0;
  local_110[6] = 0;
  local_110[7] = 0;
  local_c0 = 0;
  local_b8 = 0x8000000000;
  uStack_b0 = 0xffffffff;
  local_a0 = 0;
  local_98 = 0;
  local_90[0] = 0;
  local_90[1] = 0;
  local_70 = 0;
  local_68 = 0x8000000000;
  uStack_60 = 0xffffffff;
  local_50 = 0;
  local_48 = 0;
  local_13c = 0x80;
  local_138 = 0xffffffff;
  FUN_140837470(local_198);
  FUN_140837470(local_198 + 2,param_2 + 0x10);
  local_178 = *(undefined1 *)(param_2 + 0x20);
  local_174 = *(undefined4 *)(param_2 + 0x24);
  local_170 = *(undefined1 *)(param_2 + 0x28);
  local_16f = *(undefined1 *)(param_2 + 0x29);
  FUN_1408c57c0(local_168,param_2 + 0x30);
  local_118 = *(undefined1 *)(param_2 + 0x80);
  FUN_140837470(local_110,param_2 + 0x88);
  FUN_140837470(local_110 + 2,param_2 + 0x98);
  FUN_140837470(local_110 + 4,param_2 + 0xa8);
  FUN_1408c57c0(local_110 + 6,param_2 + 0xb8);
  FUN_1408c57c0(local_90,param_2 + 0x108);
  lVar1 = *param_1;
  local_40 = param_3;
  uVar2 = FUN_141c312d0(param_1,DAT_1457f42d8);
  (**(code **)(lVar1 + 0x218))(param_1,uVar2,local_198);
  local_48 = 0;
  if (local_50 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_90,0);
  if (local_70 != 0) {
    FUN_141962110();
  }
  if (local_90[0] != 0) {
    FUN_141962110();
  }
  local_98 = 0;
  if (local_a0 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_110 + 6,0);
  if (local_c0 != 0) {
    FUN_141962110();
  }
  if (local_110[6] != 0) {
    FUN_141962110();
  }
  if (local_110[4] != 0) {
    FUN_141962110();
  }
  if (local_110[2] != 0) {
    FUN_141962110();
  }
  if (local_110[0] != 0) {
    FUN_141962110();
  }
  local_120 = 0;
  if (local_128 != 0) {
    FUN_141962110();
  }
  FUN_1408de910(local_168,0);
  if (local_148 != 0) {
    FUN_141962110();
  }
  if (local_168[0] != 0) {
    FUN_141962110();
  }
  if (local_198[2] != 0) {
    FUN_141962110();
  }
  if (local_198[0] != 0) {
    FUN_141962110();
  }
  FUN_1408c3b80(param_2);
  return;
}


