/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstMemberProp;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates the calls of members: the methods of classes, the JavaScript methods of arrays, lists and strings, and
 * the functions in fields. The same decision serves the generation and the type inference.
 */
public final class CallExpressionForMemberProcessor {
    private final CallExpressionForArrayListProcessor arrayListProcessor;
    private final CallExpressionForArrayProcessor arrayProcessor;
    private final ByteCodeCompiler compiler;
    private final CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor;
    private final CallExpressionForStringProcessor stringProcessor;

    /**
     * Constructs a new CallExpressionForMemberProcessor.
     *
     * @param compiler                     the bytecode compiler instance
     * @param functionalInterfaceProcessor the processor that calls functions
     */
    public CallExpressionForMemberProcessor(
            ByteCodeCompiler compiler, CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor) {
        this.compiler = compiler;
        this.functionalInterfaceProcessor = functionalInterfaceProcessor;
        arrayListProcessor = new CallExpressionForArrayListProcessor(compiler);
        arrayProcessor = new CallExpressionForArrayProcessor(compiler);
        stringProcessor = new CallExpressionForStringProcessor(compiler);
    }

    /**
     * Generate a call.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the call
     * @param memberExpr  the called member
     * @param args        the arguments
     * @param hasReceiver true if the receiver is on the stack already
     * @throws Swc4jByteCodeCompilerException if there is no such method
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            Swc4jAstMemberExpr memberExpr,
            List<Swc4jAstExprOrSpread> args,
            boolean hasReceiver) throws Swc4jByteCodeCompilerException {
        MemberCall call = resolve(ast, memberExpr, args);
        if (call.method != null && call.method.methodInfo().isStatic()) {
            CallUtils.generateCall(compiler, code, classWriter, args, call.argTypes, call.method);
            return;
        }
        if (call.location != null && !hasReceiver) {
            call.location.generateValue(code, classWriter);
        } else if (!hasReceiver) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, memberExpr.getObj(), call.receiverType);
        } else if (call.location != null) {
            call.location.generateLoad(code, classWriter);
        }
        if (call.location != null) {
            functionalInterfaceProcessor.generateCall(code, classWriter, ast, call.location.getType(), args);
        } else if (call.method != null) {
            CallUtils.generateCall(compiler, code, classWriter, args, call.argTypes, call.method);
        } else {
            call.apiProcessor.generateCall(code, classWriter, new BaseApiCallProcessor.ApiCall(
                    ast, memberExpr.getObj(), call.receiverType, call.methodName, args));
        }
    }

    private BaseApiCallProcessor getApiProcessor(String receiverType) {
        if (TypeConversionUtils.isArrayDescriptor(receiverType)) {
            return arrayProcessor;
        }
        return switch (receiverType) {
            case ConstantJavaType.LJAVA_UTIL_ARRAYLIST -> arrayListProcessor;
            case ConstantJavaType.LJAVA_LANG_STRING -> stringProcessor;
            default -> null;
        };
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the location of a field that holds a function.
     */
    private ValueLocation getFunctionLocation(Swc4jAstMemberExpr memberExpr) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, memberExpr);
        return location != null && functionalInterfaceProcessor.getReturnType(location.getType()) != null ? location : null;
    }

    /**
     * Infer the type of the result of a call.
     *
     * @param ast        the call
     * @param memberExpr the called member
     * @param args       the arguments
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if there is no such method
     */
    public String inferType(ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        MemberCall call = resolve(ast, memberExpr, args);
        if (call.location != null) {
            return functionalInterfaceProcessor.getReturnType(call.location.getType());
        }
        if (call.method != null) {
            return call.method.methodInfo().returnType();
        }
        String returnType = call.apiProcessor.getReturnType(call.receiverType, call.methodName);
        return returnType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : returnType;
    }

    private boolean isImported(String receiverType) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(receiverType));
        return typeInfo != null && !typeInfo.isDeclaredInTypeScript() && !typeInfo.getMethods().isEmpty();
    }

    private MemberCall resolve(ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstMemberProp prop = memberExpr.getProp();
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        if (name == null) {
            ValueLocation location = getFunctionLocation(memberExpr);
            if (location != null) {
                return new MemberCall(null, null, List.of(), null, null, location);
            }
            throw getException(memberExpr, "Could not determine method name");
        }
        List<String> argTypes = CallUtils.inferArgumentTypes(compiler, args, "method calls");
        String memberName = prop instanceof Swc4jAstPrivateName ? MemberResolver.getPrivateName(name) : name;
        MemberResolver memberResolver = compiler.getMemberResolver();
        String classInternalName = ValueLocation.getClassReference(compiler, memberExpr.getObj());
        if (classInternalName != null) {
            MemberResolver.ResolvedMethod method =
                    memberResolver.findMethod(ast, classInternalName, memberName, argTypes);
            if (method == null) {
                ValueLocation location = getFunctionLocation(memberExpr);
                if (location == null) {
                    throw CallUtils.getNotFoundException(
                            compiler, ast, classInternalName.replace('/', '.') + "." + memberName, argTypes);
                }
                return new MemberCall(null, name, argTypes, null, null, location);
            }
            if (!method.methodInfo().isStatic()) {
                throw getException(ast,
                        "Method is not static: " + classInternalName.replace('/', '.') + "." + memberName);
            }
            return new MemberCall(null, name, argTypes, method, null, null);
        }
        String receiverType = compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj());
        if (receiverType == null || TypeConversionUtils.isPrimitiveType(receiverType)
                || ConstantJavaType.ABBR_VOID.equals(receiverType)) {
            throw getException(memberExpr, "Method '" + memberName + "' cannot be called on type "
                    + (receiverType == null ? "null" : TypeConversionUtils.descriptorToTypeName(receiverType)));
        }
        BaseApiCallProcessor apiProcessor = getApiProcessor(receiverType);
        MemberCall apiCall = new MemberCall(receiverType, name, argTypes, null, apiProcessor, null);
        // An imported class has its Java methods first
        if (apiProcessor != null && (TypeConversionUtils.isArrayDescriptor(receiverType)
                || !isImported(receiverType) && apiProcessor.getReturnType(receiverType, name) != null)) {
            return apiCall;
        }
        String owner = TypeConversionUtils.descriptorToInternalName(receiverType);
        MemberResolver.ResolvedMethod method = memberResolver.findMethod(ast, owner, memberName, argTypes);
        if (method != null) {
            if (method.methodInfo().isStatic()) {
                throw getException(ast, "Method is static: " + owner.replace('/', '.') + "." + memberName);
            }
            return new MemberCall(receiverType, name, argTypes, method, null, null);
        }
        ValueLocation location = getFunctionLocation(memberExpr);
        if (location != null) {
            return new MemberCall(receiverType, name, argTypes, null, null, location);
        }
        if (apiProcessor != null) {
            return apiCall;
        }
        throw CallUtils.getNotFoundException(compiler, ast, owner.replace('/', '.') + "." + memberName, argTypes);
    }

    /**
     * The target of a call: a method, a JavaScript method, or a function in a field.
     */
    private record MemberCall(
            String receiverType,
            String methodName,
            List<String> argTypes,
            MemberResolver.ResolvedMethod method,
            BaseApiCallProcessor apiProcessor,
            ValueLocation location) {
    }
}
