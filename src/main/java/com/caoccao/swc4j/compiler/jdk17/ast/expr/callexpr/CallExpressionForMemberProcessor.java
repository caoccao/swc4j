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
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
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
     * Generate the call.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param memberExpr  the callee
     * @param args        the arguments
     * @param hasReceiver true if the receiver is on the stack already
     * @throws Swc4jByteCodeCompilerException if there is no matching method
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
            CallUtils.generateCall(compiler, code, classWriter, ast, call.args, call.method);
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
            CallUtils.generateCall(compiler, code, classWriter, ast, call.args, call.method);
            String returnType = getReturnType(call);
            if (!returnType.equals(call.method.methodInfo().returnType())) {
                // The method returns its receiver, which has a more specific type here
                code.checkcast(classWriter.getConstantPool().addClass(
                        TypeConversionUtils.descriptorToInternalName(returnType)));
            }
        } else {
            LineNumberUtils.setLineNumber(compiler, code, ast);
            call.apiProcessor.generateCall(code, classWriter, new BaseApiCallProcessor.ApiCall(
                    ast, memberExpr.getObj(), call.receiverType, call.methodName, args));
            GenericTypeInfo.ElementType elementType = getReturnedElementType(call);
            if (elementType != null) {
                ValueConversionUtils.convertElement(compiler, code, classWriter, ast, elementType.getBoxedType());
            }
        }
    }

    private BaseApiCallProcessor getApiProcessor(String receiverType) {
        if (TypeConversionUtils.isArrayDescriptor(receiverType)) {
            return arrayProcessor;
        }
        return switch (receiverType) {
            case ConstantJavaType.LJAVA_UTIL_ARRAYLIST, ConstantJavaType.LJAVA_UTIL_LIST -> arrayListProcessor;
            case ConstantJavaType.LJAVA_LANG_STRING -> stringProcessor;
            default -> null;
        };
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the location if its value can be called.
     */
    private ValueLocation getFunctionLocation(ValueLocation location) {
        return location != null && functionalInterfaceProcessor.getReturnType(location.getType()) != null
                ? location : null;
    }

    /**
     * Get the return type of a method. A method that returns {@code this} returns the type of the receiver.
     */
    private String getReturnType(MemberCall call) {
        MethodInfo methodInfo = call.method.methodInfo();
        return methodInfo.signature().isReturningThis() && !methodInfo.isStatic()
                && ClassHierarchyUtils.isAssignable(compiler, call.receiverType, methodInfo.returnType())
                ? call.receiverType : methodInfo.returnType();
    }

    /**
     * Get the declared type of the element that a list method returns.
     *
     * @return the type or null if the method returns something else or if the type is not declared
     */
    private GenericTypeInfo.ElementType getReturnedElementType(MemberCall call) {
        if (call.apiProcessor != arrayListProcessor
                || !CallExpressionForArrayListProcessor.isReturningElement(call.methodName)) {
            return null;
        }
        return call.receiverTypeInfo == null || call.receiverTypeInfo.isRecord()
                ? null : call.receiverTypeInfo.getElementType();
    }

    /**
     * Infer the type of a method call together with the types of the elements of the result.
     *
     * @param ast        the call
     * @param memberExpr the callee
     * @param args       the arguments
     * @return the types
     * @throws Swc4jByteCodeCompilerException if the method cannot be determined
     */
    public GenericTypeInfo.ElementType inferElementType(
            ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        MemberCall call = resolve(ast, memberExpr, args);
        if (call.location != null) {
            return new GenericTypeInfo.ElementType(
                    functionalInterfaceProcessor.getReturnType(call.location.getType()), null);
        }
        if (call.method != null) {
            return new GenericTypeInfo.ElementType(
                    getReturnType(call), call.method.methodInfo().signature().returnTypeInfo());
        }
        GenericTypeInfo.ElementType elementType = getReturnedElementType(call);
        if (elementType != null) {
            return new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }
        String returnType = call.apiProcessor.getReturnType(call.receiverType, call.methodName);
        return new GenericTypeInfo.ElementType(
                returnType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : returnType,
                call.apiProcessor == arrayListProcessor
                        && CallExpressionForArrayListProcessor.isReturningSameElements(call.methodName)
                        ? call.receiverTypeInfo : null);
    }

    /**
     * Infer the type of a method call.
     *
     * @param ast        the call
     * @param memberExpr the callee
     * @param args       the arguments
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if the method cannot be determined
     */
    public String inferType(ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        return inferElementType(ast, memberExpr, args).type();
    }

    private boolean isImported(String receiverType) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(receiverType));
        return typeInfo != null && typeInfo.isImported();
    }

    private MemberCall resolve(ISwc4jAst ast, Swc4jAstMemberExpr memberExpr, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstMemberProp prop = memberExpr.getProp();
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        if (name == null) {
            ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr));
            if (location != null) {
                return new MemberCall(null, null, null, List.of(), null, null, location);
            }
            throw getException(memberExpr, "Could not determine method name");
        }
        List<Argument> arguments = CallUtils.inferArguments(compiler, args, "method calls");
        String memberName = prop instanceof Swc4jAstPrivateName ? MemberResolver.getPrivateName(name) : name;
        MemberResolver memberResolver = compiler.getMemberResolver();
        String classInternalName = ValueLocation.getClassReference(compiler, memberExpr.getObj());
        if (classInternalName != null) {
            MemberResolver.ResolvedMethod method =
                    memberResolver.findMethod(ast, classInternalName, memberName, arguments, null);
            if (method == null) {
                ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr));
                if (location == null) {
                    throw CallUtils.getNotFoundException(
                            compiler, ast, classInternalName.replace('/', '.') + "." + memberName, arguments);
                }
                return new MemberCall(null, null, name, arguments, null, null, location);
            }
            if (!method.methodInfo().isStatic()) {
                throw getException(ast,
                        "Method is not static: " + classInternalName.replace('/', '.') + "." + memberName);
            }
            return new MemberCall(null, null, name, arguments, method, null, null);
        }
        GenericTypeInfo.ElementType receiver = compiler.getTypeResolver().inferElementType(memberExpr.getObj());
        String receiverType = receiver.type();
        if (receiverType == null || TypeConversionUtils.isPrimitiveType(receiverType)
                || ConstantJavaType.ABBR_VOID.equals(receiverType)) {
            throw getException(memberExpr, "Method '" + memberName + "' cannot be called on type "
                    + (receiverType == null ? "null" : TypeConversionUtils.descriptorToTypeName(receiverType)));
        }
        BaseApiCallProcessor apiProcessor = getApiProcessor(receiverType);
        MemberCall apiCall = new MemberCall(receiverType, receiver.genericTypeInfo(), name, arguments, null, apiProcessor, null);
        if (TypeConversionUtils.isArrayDescriptor(receiverType)) {
            // An element of the array can be a function
            ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
            return location == null ? apiCall : new MemberCall(receiverType, receiver.genericTypeInfo(), name, arguments, null, null, location);
        }
        // An imported class has its Java methods first
        if (apiProcessor != null && !isImported(receiverType)
                && apiProcessor.getReturnType(receiverType, name) != null) {
            return apiCall;
        }
        String owner = TypeConversionUtils.descriptorToInternalName(receiverType);
        MemberResolver.ResolvedMethod method =
                memberResolver.findMethod(ast, owner, memberName, arguments, receiverType);
        if (method != null) {
            if (method.methodInfo().isStatic()) {
                throw getException(ast, "Method is static: " + owner.replace('/', '.') + "." + memberName);
            }
            return new MemberCall(receiverType, receiver.genericTypeInfo(), name, arguments, method, null, null);
        }
        ValueLocation location = getFunctionLocation(ValueLocation.of(compiler, memberExpr, receiver));
        if (location != null) {
            return new MemberCall(receiverType, receiver.genericTypeInfo(), name, arguments, null, null, location);
        }
        if (apiProcessor != null) {
            return apiCall;
        }
        throw CallUtils.getNotFoundException(compiler, ast, owner.replace('/', '.') + "." + memberName, arguments);
    }

    /**
     * The target of a call: a method, a JavaScript method, or a function in a field.
     */
    private record MemberCall(
            String receiverType,
            GenericTypeInfo receiverTypeInfo,
            String methodName,
            List<Argument> args,
            MemberResolver.ResolvedMethod method,
            BaseApiCallProcessor apiProcessor,
            ValueLocation location) {
    }
}
