
void FUN_140a4b080(undefined8 param_1,longlong param_2)

{
  void *pvVar1;
  longlong lVar2;
  void *local_48;
  ulonglong local_40;
  void *local_38;
  ulonglong local_30;
  void *local_28;
  int local_20;
  undefined4 local_1c;
  void *local_18;
  int local_10;
  undefined4 local_c;
  
  local_38 = (void *)0x0;
  local_30 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_38);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_38);
  }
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
  pvVar1 = local_48;
  local_28 = (void *)0x0;
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  lVar2 = (longlong)(int)local_40;
  local_20 = (int)local_40;
  if ((int)local_40 == 0) {
    local_1c = 0;
  }
  else {
    FUN_1407f0780(&local_28,local_40 & 0xffffffff,0);
    memcpy(local_28,pvVar1,lVar2 * 2);
  }
  pvVar1 = local_38;
  lVar2 = (longlong)(int)local_30;
  local_18 = (void *)0x0;
  local_10 = (int)local_30;
  if ((int)local_30 == 0) {
    local_c = 0;
  }
  else {
    FUN_1407f0780(&local_18,local_30 & 0xffffffff,0);
    memcpy(local_18,pvVar1,lVar2 * 2);
  }
  FUN_1408d6750(param_1,&local_18,&local_28);
  if (local_48 != (void *)0x0) {
    FUN_141962110();
  }
  if (local_38 != (void *)0x0) {
    FUN_141962110();
  }
  return;
}


