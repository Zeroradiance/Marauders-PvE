
void FUN_140a48940(undefined8 param_1,longlong param_2)

{
  void *pvVar1;
  longlong lVar2;
  undefined4 local_res10 [2];
  undefined4 local_res20 [2];
  void *local_58;
  ulonglong local_50;
  void *local_48;
  ulonglong local_40;
  void *local_38;
  int local_30;
  undefined4 local_2c;
  void *local_28;
  int local_20;
  undefined4 local_1c;
  
  local_48 = (void *)0x0;
  local_40 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_48);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_48);
  }
  local_58 = (void *)0x0;
  local_50 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_58);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_58);
  }
  local_res20[0] = 0;
  FUN_141c298b0();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res20);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res20);
  }
  local_res10[0] = 0;
  FUN_141c298b0();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res10);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res10);
  }
  pvVar1 = local_58;
  local_38 = (void *)0x0;
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  lVar2 = (longlong)(int)local_50;
  local_30 = (int)local_50;
  if ((int)local_50 == 0) {
    local_2c = 0;
  }
  else {
    FUN_1407f0780(&local_38,local_50 & 0xffffffff,0);
    memcpy(local_38,pvVar1,lVar2 * 2);
  }
  pvVar1 = local_48;
  lVar2 = (longlong)(int)local_40;
  local_28 = (void *)0x0;
  local_20 = (int)local_40;
  if ((int)local_40 == 0) {
    local_1c = 0;
  }
  else {
    FUN_1407f0780(&local_28,local_40 & 0xffffffff,0);
    memcpy(local_28,pvVar1,lVar2 * 2);
  }
  FUN_14093a4b0(param_1,&local_28,&local_38,local_res20[0],local_res10[0]);
  if (local_58 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_48 != (void *)0x0) {
    FUN_141962110();
  }
  return;
}


