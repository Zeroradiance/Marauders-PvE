
void FUN_140a4ce20(undefined8 param_1,longlong param_2)

{
  void *_Src;
  longlong lVar1;
  undefined4 local_res10 [4];
  undefined8 local_res20;
  void *local_38;
  ulonglong local_30;
  void *local_28;
  int local_20;
  undefined4 local_1c;
  
  local_res20 = 0;
  FUN_141c29f90();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_res20);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_res20);
  }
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
  local_res10[0] = 0;
  FUN_141c298b0();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res10);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res10);
  }
  _Src = local_38;
  local_28 = (void *)0x0;
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  lVar1 = (longlong)(int)local_30;
  local_20 = (int)local_30;
  if ((int)local_30 == 0) {
    local_1c = 0;
  }
  else {
    FUN_1407f0780(&local_28,local_30 & 0xffffffff,0);
    memcpy(local_28,_Src,lVar1 * 2);
  }
  FUN_1408f4980(param_1,local_res20,&local_28,local_res10[0]);
  if (local_38 != (void *)0x0) {
    FUN_141962110();
  }
  return;
}


