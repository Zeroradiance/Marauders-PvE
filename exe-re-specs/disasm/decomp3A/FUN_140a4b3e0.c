
void FUN_140a4b3e0(undefined8 param_1,longlong param_2)

{
  void *_Src;
  longlong lVar1;
  undefined4 local_res10 [2];
  void *local_28;
  ulonglong local_20;
  void *local_18;
  int local_10;
  undefined4 local_c;
  
  local_res10[0] = 0;
  FUN_141c298b0();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,local_res10);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),local_res10);
  }
  local_28 = (void *)0x0;
  local_20 = 0;
  FUN_141c2a250();
  if (*(longlong *)(param_2 + 0x20) == 0) {
    *(undefined8 *)(param_2 + 0x80) = *(undefined8 *)(*(longlong *)(param_2 + 0x80) + 0x20);
    FUN_141c38c20(param_2,&local_28);
  }
  else {
    FUN_141c38bf0(param_2,*(undefined8 *)(param_2 + 0x18),&local_28);
  }
  _Src = local_28;
  local_18 = (void *)0x0;
  *(ulonglong *)(param_2 + 0x20) =
       (ulonglong)(*(longlong *)(param_2 + 0x20) != 0) + *(longlong *)(param_2 + 0x20);
  lVar1 = (longlong)(int)local_20;
  local_10 = (int)local_20;
  if ((int)local_20 == 0) {
    local_c = 0;
  }
  else {
    FUN_1407f0780(&local_18,local_20 & 0xffffffff,0);
    memcpy(local_18,_Src,lVar1 * 2);
  }
  FUN_1408d8570(param_1,local_res10[0],&local_18);
  if (local_28 != (void *)0x0) {
    FUN_141962110();
  }
  return;
}


